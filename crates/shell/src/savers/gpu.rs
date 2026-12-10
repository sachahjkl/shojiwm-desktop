//! What the flat and the solid painters share: how many samples, the multisampled targets, the
//! buffers that grow, and the picture that a step gives them.

use anti_webui::gpu::wgpu;
use std::rc::Rc;

/// 4 samples a pixel, or 1 on a software renderer (lavapipe, llvmpipe): there each sample is CPU
/// time, and the edges stay rough.
pub fn samples(device: &wgpu::Device) -> u32 {
    if device.adapter_info().device_type == wgpu::DeviceType::Cpu {
        1
    } else {
        4
    }
}

/// A texture to draw into, `size` big, with `samples` samples a pixel.
pub fn target(
    device: &wgpu::Device,
    size: (u32, u32),
    samples: u32,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A buffer written once a step, grown (never shrunk) while the saver runs: the size it needs
/// settles in the first seconds.
pub struct Grown {
    label: &'static str,
    usage: wgpu::BufferUsages,
    /// The smallest size it is made with, in bytes.
    least: u64,
    buffer: Option<(wgpu::Buffer, u64)>,
}

impl Grown {
    pub fn new(label: &'static str, usage: wgpu::BufferUsages, least: u64) -> Self {
        Self {
            label,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            least,
            buffer: None,
        }
    }

    /// Writes `data` at its start, made bigger first if it does not fit. `None` for no data.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &[u8],
    ) -> Option<&wgpu::Buffer> {
        let needed = data.len() as u64;
        if needed == 0 {
            return None;
        }
        if self.buffer.as_ref().is_none_or(|(_, size)| *size < needed) {
            let size = needed.next_power_of_two().max(self.least);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size,
                usage: self.usage,
                mapped_at_creation: false,
            });
            self.buffer = Some((buffer, size));
        }
        let (buffer, _) = self.buffer.as_ref().expect("just made");
        queue.write_buffer(buffer, 0, data);
        Some(buffer)
    }
}

pub fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

pub fn index_bytes(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|i| i.to_ne_bytes()).collect()
}

/// What one step drew, told apart from the last by its number alone: comparing pictures would
/// cost as much as drawing them.
pub struct Shot<T> {
    serial: u64,
    pub picture: Rc<T>,
}

impl<T> Shot<T> {
    pub fn new(serial: u64, picture: T) -> Self {
        Self {
            serial,
            picture: Rc::new(picture),
        }
    }
}

impl<T> Clone for Shot<T> {
    fn clone(&self) -> Self {
        Self {
            serial: self.serial,
            picture: self.picture.clone(),
        }
    }
}

impl<T> PartialEq for Shot<T> {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}
