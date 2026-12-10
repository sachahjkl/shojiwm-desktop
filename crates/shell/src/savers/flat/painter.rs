//! The one painter of the flat savers: one pipeline, the sketch's vertices and indices written
//! once per step, one draw.

use super::Sketch;
use super::sketch::VERTEX_FLOATS;
use crate::savers::gpu::{self, Grown, Shot};
use anti_webui::gpu::{GpuFrame, GpuInit, GpuPaint, wgpu};

const SHADER: &str = include_str!("shader.wgsl");

pub struct Painter {
    pipeline: wgpu::RenderPipeline,
    vertices: Grown,
    indices: Grown,
    globals: wgpu::Buffer,
    bind: wgpu::BindGroup,
    format: wgpu::TextureFormat,
    samples: u32,
    /// The multisampled colour for one size of the box, resolved into it; `None` with one sample.
    multisampled: Option<((u32, u32), wgpu::TextureView)>,
}

impl GpuPaint for Painter {
    type Props = Shot<Sketch>;

    fn new(gpu: &GpuInit<'_>) -> Self {
        let device = gpu.device;
        // Colours are sRGB and blend as such: written as they are, as the rest of the window is.
        let format = gpu.format;
        let samples = gpu::samples(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flat saver"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flat saver"),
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
            label: Some("flat saver"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("flat saver"),
                    bind_group_layouts: &[Some(&layout)],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (VERTEX_FLOATS * 4) as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x4, 2 => Float32x2
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flat saver globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flat saver"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        Painter {
            pipeline,
            vertices: Grown::new("flat saver vertices", wgpu::BufferUsages::VERTEX, 64 << 10),
            indices: Grown::new("flat saver indices", wgpu::BufferUsages::INDEX, 32 << 10),
            globals,
            bind,
            format,
            samples,
            multisampled: None,
        }
    }

    fn render(&mut self, shot: &Shot<Sketch>, frame: &mut GpuFrame<'_>) {
        let sketch = &*shot.picture;
        let (w, h) = frame.size;
        let scale = frame.scale.max(1e-3);
        let (lw, lh) = (w.max(1) as f32 / scale, h.max(1) as f32 / scale);
        frame.queue.write_buffer(
            &self.globals,
            0,
            &gpu::bytes(&[2.0 / lw, -2.0 / lh, scale, 0.0]),
        );
        if self.samples > 1
            && self
                .multisampled
                .as_ref()
                .is_none_or(|(s, _)| *s != frame.size)
        {
            let view = gpu::target(
                frame.device,
                frame.size,
                self.samples,
                self.format,
                "flat saver colour",
            );
            self.multisampled = Some((frame.size, view));
        }
        let count = sketch.indices().len() as u32;
        let vertices =
            self.vertices
                .write(frame.device, frame.queue, &gpu::bytes(sketch.vertices()));
        let indices = self.indices.write(
            frame.device,
            frame.queue,
            &gpu::index_bytes(sketch.indices()),
        );
        let (view, resolve) = match &self.multisampled {
            Some((_, multi)) => (multi, Some(frame.target)),
            None => (frame.target, None),
        };
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flat saver"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        // Transparent: the box's background shows behind.
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: if resolve.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        let (Some(vertices), Some(indices)) = (vertices, indices) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..count, 0, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{KINDS, Make, Options};
    use super::super::sketch_of;
    use super::*;
    use anti_webui::wgpu::Gpu;

    const W: u32 = 384;
    const H: u32 = 216;

    /// Draws `shot` into a box W by H and reads it back, as premultiplied RGBA.
    fn draw(gpu: &Gpu, painter: &mut Painter, shot: &Shot<Sketch>) -> Vec<u8> {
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
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        painter.render(
            shot,
            &mut GpuFrame {
                device: &gpu.device,
                queue: &gpu.queue,
                encoder: &mut encoder,
                target: &view,
                target_srgb: None,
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

    /// Each flat saver, after ten seconds, drawn by the real pipeline: something shows, in more
    /// than a few shades, and every pixel is premultiplied (no colour above its alpha). wgpu panics on any validation error. Skipped without a GPU.
    #[test]
    fn every_flat_saver_is_drawn_by_the_pipeline() {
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
        let init = GpuInit {
            device: &gpu.device,
            queue: &gpu.queue,
            format: wgpu::TextureFormat::Rgba8Unorm,
            srgb_format: None,
        };
        for kind in KINDS {
            let Some(Make::Flat(make)) = kind.make else {
                continue;
            };
            let mut saver = make(W as f32, H as f32, &options);
            let dt = saver.step_time();
            for _ in 0..(10.0 / dt) as usize {
                saver.step(dt);
            }
            let shot = Shot::new(1, sketch_of(&*saver));
            let mut painter = Painter::new(&init);
            let picture = draw(&gpu, &mut painter, &shot);
            let pixels: Vec<&[u8]> = picture.chunks(4).collect();
            let drawn = pixels.iter().filter(|p| p[3] > 8).count();
            assert!(
                drawn > pixels.len() / 400,
                "{}: {drawn} of {} pixels drawn",
                kind.id,
                pixels.len()
            );
            let shades: std::collections::HashSet<u32> = pixels
                .iter()
                .filter(|p| p[3] > 8)
                .map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 + p[3] as u32)
                .collect();
            assert!(shades.len() > 4, "{}: flat", kind.id);
            let over = pixels
                .iter()
                // Each blend rounds to 8 bits: a few layers can stray by a few steps.
                .find(|p| p[0].max(p[1]).max(p[2]) > p[3].saturating_add(4));
            assert!(over.is_none(), "{}: not premultiplied: {over:?}", kind.id);
        }
    }
}
