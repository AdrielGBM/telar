//! The pools a frame borrows its textures and per-use uniforms from.

use std::marker::PhantomData;

use renderer_cache::ScratchPool;
use wgpu::util::DeviceExt;

use crate::primitives::layer::{LayerPipeline, LayerTextures};

// Prefer Rgba8Unorm: shaders output sRGB-encoded values, so the GPU must not encode again on write. Bgra8Unorm is the fallback for drivers that do not expose it.
pub(super) fn preferred_format(
    capabilities: &wgpu::SurfaceCapabilities,
) -> Option<wgpu::TextureFormat> {
    capabilities
        .formats
        .iter()
        .find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm))
        .or_else(|| {
            capabilities
                .formats
                .iter()
                .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm))
        })
        .or_else(|| capabilities.formats.first())
        .copied()
}

/// Bind groups for a uniform written once per use, as a layer's viewport or a rounded clip is, so a use costs a buffer write rather than an allocation.
pub(super) struct UniformPool<T> {
    layout: wgpu::BindGroupLayout,
    label: &'static str,
    slots: ScratchPool<(), (wgpu::Buffer, wgpu::BindGroup)>,
    _value: PhantomData<T>,
}

impl<T: bytemuck::Pod> UniformPool<T> {
    pub(super) fn new(layout: &wgpu::BindGroupLayout, label: &'static str) -> Self {
        Self {
            layout: layout.clone(),
            label,
            slots: ScratchPool::new(),
            _value: PhantomData,
        }
    }

    /// A bind group holding `value` until the next frame begins.
    pub(super) fn take(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        value: &T,
    ) -> wgpu::BindGroup {
        let slot = match self.slots.take(&()) {
            Some(slot) => {
                queue.write_buffer(&slot.0, 0, bytemuck::bytes_of(value));
                slot
            }
            None => uniform_bind_group(device, &self.layout, self.label, value),
        };
        let bind_group = slot.1.clone();
        self.slots.give_after_frame((), slot);
        bind_group
    }

    pub(super) fn begin_frame(&mut self) {
        self.slots.begin_frame();
    }

    pub(super) fn end_frame(&mut self) {
        self.slots.end_frame();
    }

    pub(super) fn clear(&mut self) {
        self.slots.clear();
    }
}

/// Copies of what a layer is drawn over, by size.
pub(super) type BackdropPool = ScratchPool<(u32, u32), (wgpu::Texture, wgpu::TextureView)>;

// Every use a backdrop has, so any of one size can serve as the copy of the target or as the part of it a blur reads.
pub(super) const BACKDROP_USAGE: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT
    .union(wgpu::TextureUsages::COPY_SRC)
    .union(wgpu::TextureUsages::COPY_DST)
    .union(wgpu::TextureUsages::TEXTURE_BINDING);

/// A single-sample texture to draw into and read from, and the view of all of it.
pub(crate) fn scratch_texture(
    device: &wgpu::Device,
    label: &'static str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

// Rounded up to a multiple of 64, so pool textures are reused across subpixel-layout variations that produce slightly different exact dimensions.
pub(super) fn bucket_size(size: u32) -> u32 {
    const B: u32 = 64;
    size.div_ceil(B) * B
}

/// What layers and shadow captures are drawn through, by the bucket each was allocated for.
pub(super) type LayerTexturePool = ScratchPool<(u32, u32), LayerTextures>;

pub(super) fn take_layer_textures(
    pool: &mut LayerTexturePool,
    pipeline: &LayerPipeline,
    device: &wgpu::Device,
    (width, height): (u32, u32),
) -> LayerTextures {
    pool.take(&(width, height))
        .unwrap_or_else(|| pipeline.create_layer_textures(device, width, height))
}

/// A uniform buffer holding `value` and the bind group that binds it through `layout`.
pub(super) fn uniform_bind_group<T: bytemuck::Pod>(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    label: &'static str,
    value: &T,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, bind_group)
}

#[cfg(test)]
#[path = "pool.test.rs"]
mod tests;
