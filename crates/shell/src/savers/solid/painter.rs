//! The one painter of the solid savers: one pipeline, every mesh in one vertex buffer, the
//! frame's instances written once per step and drawn with one instanced draw per mesh.

use super::mesh::{self, FLOATS};
use super::{INSTANCE_FLOATS, Mesh, Shot, math};
use anti_webui::gpu::{GpuFrame, GpuInit, GpuPaint, wgpu};
use std::ops::Range;
use wgpu::util::DeviceExt;

const SHADER: &str = include_str!("shader.wgsl");
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// The floats of the shader's `Globals`.
const GLOBAL_FLOATS: usize = 16 + 4 * 7;
const INSTANCE_BYTES: u64 = (INSTANCE_FLOATS * 4) as u64;

/// What the passes draw into, for one size of the box.
struct Targets {
    size: (u32, u32),
    /// Multisampled colour, resolved into the box; `None` when there is one sample.
    colour: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

pub struct Painter {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    ranges: Vec<Range<u32>>,
    /// Grown, never shrunk, while the saver runs; `None` until a frame has an instance.
    instances: Option<(wgpu::Buffer, u64)>,
    globals: wgpu::Buffer,
    bind: wgpu::BindGroup,
    format: wgpu::TextureFormat,
    /// Light has to be made into colour by the shader: there is no sRGB view, as on OpenGL.
    encode: bool,
    samples: u32,
    targets: Option<Targets>,
    /// Where the instances of the frame are gathered, kept to spare an allocation a step.
    gathered: Vec<f32>,
}

impl GpuPaint for Painter {
    type Props = Shot;

    fn new(gpu: &GpuInit<'_>) -> Self {
        let device = gpu.device;
        let format = gpu.srgb_format.unwrap_or(gpu.format);
        // On a software renderer every sample is CPU time: the edges stay rough there.
        let samples = if device.adapter_info().device_type == wgpu::DeviceType::Cpu {
            1
        } else {
            4
        };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("solid saver"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solid saver"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("solid saver"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("solid saver"),
                    bind_group_layouts: &[Some(&layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: (FLOATS * 4) as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
                            6 => Float32x4, 7 => Float32x4
                        ],
                    }),
                ],
            },
            // Open tubes are seen from inside at their ends: both sides are drawn.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let meshes = mesh::build();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solid saver meshes"),
            contents: &bytes(&meshes.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("solid saver globals"),
            size: (GLOBAL_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("solid saver"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        Painter {
            pipeline,
            vertices,
            ranges: meshes.ranges,
            instances: None,
            globals,
            bind,
            format,
            encode: gpu.srgb_format.is_none(),
            samples,
            targets: None,
            gathered: Vec::new(),
        }
    }

    fn render(&mut self, shot: &Shot, frame: &mut GpuFrame<'_>) {
        let f = &*shot.frame;
        self.prepare_targets(frame.device, frame.size);

        let c = f.camera;
        let aspect = frame.size.0 as f32 / frame.size.1.max(1) as f32;
        let view_proj = math::mul(
            &math::perspective(c.fov, aspect, c.near, c.far),
            &math::look_at(c.eye, c.target, c.up),
        );
        let fog = math::linear(f.background);
        let mut globals = Vec::with_capacity(GLOBAL_FLOATS);
        globals.extend(view_proj);
        globals.extend([c.eye.x, c.eye.y, c.eye.z, f.fog]);
        globals.extend([fog[0], fog[1], fog[2], if self.encode { 1.0 } else { 0.0 }]);
        for light in [f.key, f.fill] {
            let t = light.toward.normalized();
            globals.extend([t.x, t.y, t.z, 0.0]);
            globals.extend([light.colour[0], light.colour[1], light.colour[2], 0.0]);
        }
        globals.extend([f.ambient[0], f.ambient[1], f.ambient[2], 0.0]);
        frame.queue.write_buffer(&self.globals, 0, &bytes(&globals));

        // Every mesh's instances in one buffer, each mesh's run at its own offset.
        self.gathered.clear();
        let mut runs = Vec::with_capacity(Mesh::ALL.len());
        for mesh in Mesh::ALL {
            let at = (self.gathered.len() / INSTANCE_FLOATS) as u64;
            let list = f.instances(mesh);
            self.gathered.extend_from_slice(list);
            runs.push((mesh, at, (list.len() / INSTANCE_FLOATS) as u32));
        }
        let needed = (self.gathered.len() * 4) as u64;
        if needed > 0
            && self
                .instances
                .as_ref()
                .is_none_or(|(_, size)| *size < needed)
        {
            let size = needed.next_power_of_two().max(64 * INSTANCE_BYTES);
            let buffer = frame.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("solid saver instances"),
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.instances = Some((buffer, size));
        }
        if let Some((buffer, _)) = &self.instances
            && needed > 0
        {
            frame.queue.write_buffer(buffer, 0, &bytes(&self.gathered));
        }

        // Cleared as `GpuInit::format` stores it: as light through the sRGB view, as colour
        // without one.
        let [r, g, b] = if self.encode { f.background } else { fog };
        let clear = wgpu::Color {
            r: r as f64,
            g: g as f64,
            b: b as f64,
            a: 1.0,
        };
        let shown = frame.target_srgb.unwrap_or(frame.target);
        let targets = self.targets.as_ref().expect("just made");
        let (view, resolve) = match &targets.colour {
            Some(multi) => (multi, Some(shown)),
            None => (shown, None),
        };
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("solid saver"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: if resolve.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        let Some((buffer, _)) = &self.instances else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        for (mesh, at, count) in runs {
            if count == 0 {
                continue;
            }
            // Bound at the run's offset rather than drawn from a first instance, which OpenGL
            // ES lacks.
            let start = at * INSTANCE_BYTES;
            pass.set_vertex_buffer(
                1,
                buffer.slice(start..start + count as u64 * INSTANCE_BYTES),
            );
            pass.draw(self.ranges[mesh as usize].clone(), 0..count);
        }
    }
}

impl Painter {
    /// The multisampled colour and the depth for a box of `size`, made again when it changes.
    fn prepare_targets(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = |format, label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0.max(1),
                        height: size.1.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: self.samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        self.targets = Some(Targets {
            size,
            colour: (self.samples > 1).then(|| texture(self.format, "solid saver colour")),
            depth: texture(DEPTH, "solid saver depth"),
        });
    }
}

fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::{KINDS, Make, Options};
    use super::super::{Frame, shoot};
    use super::*;
    use anti_webui::wgpu::Gpu;

    const W: u32 = 384;
    const H: u32 = 216;

    /// Draws `shot` into a box W by H and reads it back, as RGBA in sRGB.
    fn draw(gpu: &Gpu, painter: &mut Painter, shot: &Shot, srgb: bool) -> Vec<u8> {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
        });
        let view = texture.create_view(&Default::default());
        let srgb_view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            ..Default::default()
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        painter.render(
            shot,
            &mut GpuFrame {
                device: &gpu.device,
                queue: &gpu.queue,
                encoder: &mut encoder,
                target: &view,
                target_srgb: srgb.then_some(&srgb_view),
                size: (W, H),
                scale: 1.0,
            },
        );
        let row = (W * 4).div_ceil(256) * 256;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * H) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(H),
                },
            },
            wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("polled");
        let data = slice.get_mapped_range().expect("mapped");
        (0..H)
            .flat_map(|y| data[(y * row) as usize..(y * row + W * 4) as usize].to_vec())
            .collect()
    }

    /// Each solid saver, after ten seconds, drawn by the real pipeline with and without the sRGB
    /// view: the background shows, solids show over it in more than one shade, and both ways of
    /// storing colour give the same picture. wgpu panics on any validation error. Skipped
    /// without a GPU.
    #[test]
    fn every_scene_is_drawn_by_the_pipeline() {
        let gpu = match Gpu::headless() {
            Ok(g) => g,
            Err(e) => {
                eprintln!("skipping: {e}");
                return;
            }
        };
        let options = Options {
            bubbles: 12,
            star_speed: 2,
        };
        for kind in KINDS {
            let Some(Make::Solid(make)) = kind.make else {
                continue;
            };
            let mut scene = make(W as f32 / H as f32, &options);
            let dt = scene.step_time();
            for _ in 0..(10.0 / dt) as usize {
                scene.step(dt);
            }
            let shot = shoot(&*scene, 1);
            assert!(shot.frame.len() > 0);
            let mut pictures = Vec::new();
            for srgb in [true, false] {
                let init = GpuInit {
                    device: &gpu.device,
                    queue: &gpu.queue,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    srgb_format: srgb.then_some(wgpu::TextureFormat::Rgba8UnormSrgb),
                };
                let mut painter = Painter::new(&init);
                pictures.push(draw(&gpu, &mut painter, &shot, srgb));
            }
            let back = Frame::new(scene.background())
                .background
                .map(|c| (c * 255.0).round() as i32);
            let pixels = |p: &Vec<u8>| -> Vec<[i32; 3]> {
                p.chunks(4)
                    .map(|c| [c[0] as i32, c[1] as i32, c[2] as i32])
                    .collect()
            };
            let a = pixels(&pictures[0]);
            let far = |p: &[i32; 3]| (0..3).map(|i| (p[i] - back[i]).abs()).max().unwrap() > 24;
            let drawn: Vec<_> = a.iter().filter(|p| far(p)).collect();
            assert!(
                drawn.len() > a.len() / 50,
                "{}: {} of {} pixels drawn",
                kind.id,
                drawn.len(),
                a.len()
            );
            let lightest = drawn.iter().map(|p| p.iter().sum::<i32>()).max().unwrap();
            let darkest = drawn.iter().map(|p| p.iter().sum::<i32>()).min().unwrap();
            assert!(lightest - darkest > 60, "{}: flat, unlit", kind.id);
            // Encoded in the shader or by the view, the same colours within rounding. Edges are
            // left out: with multisampling, the view averages light and the shader's way averages
            // encoded colour.
            let b = pixels(&pictures[1]);
            let near = |x: &[i32; 3], y: &[i32; 3]| (0..3).all(|i| (x[i] - y[i]).abs() <= 6);
            let (w, h) = (W as usize, H as usize);
            let mut inside = 0;
            let mut differ = 0;
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if ![i - 1, i + 1, i - w, i + w]
                        .iter()
                        .all(|&j| near(&a[i], &a[j]))
                    {
                        continue;
                    }
                    inside += 1;
                    if !near(&a[i], &b[i]) {
                        differ += 1;
                    }
                }
            }
            assert!(differ < inside / 200, "{}: {differ} pixels differ", kind.id);
        }
    }
}
