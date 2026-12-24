//! The scratch-texture pool layers and blur passes borrow from, bucketed by size and format, and the pools of per-use uniforms.

use std::marker::PhantomData;

use wgpu::util::DeviceExt;

// Prefer Rgba8Unorm: shaders output sRGB-encoded values, so the GPU must not encode again on write. Bgra8Unorm is the fallback for drivers that do not expose it.
pub(super) fn preferred_format(capabilities: &wgpu::SurfaceCapabilities) -> wgpu::TextureFormat {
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
        .copied()
        .unwrap_or(capabilities.formats[0])
}

/// Bind groups for a uniform written once per use, as a layer's viewport or a rounded clip is: reused round-robin within a frame and across frames, so a use costs a buffer write rather than an allocation.
pub(super) struct UniformPool<T> {
    layout: wgpu::BindGroupLayout,
    label: &'static str,
    slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    next: usize,
    _value: PhantomData<T>,
}

impl<T: bytemuck::Pod> UniformPool<T> {
    pub(super) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        label: &'static str,
        preallocated: usize,
    ) -> Self {
        let mut pool = Self {
            layout: layout.clone(),
            label,
            slots: Vec::with_capacity(preallocated),
            next: 0,
            _value: PhantomData,
        };
        for _ in 0..preallocated {
            let slot = uniform_bind_group(device, layout, label, &T::zeroed());
            pool.slots.push(slot);
        }
        pool
    }

    /// A bind group holding `value` until the pool is rewound.
    pub(super) fn take(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        value: &T,
    ) -> wgpu::BindGroup {
        let index = self.next;
        self.next += 1;
        if index == self.slots.len() {
            let slot = uniform_bind_group(device, &self.layout, self.label, value);
            self.slots.push(slot);
        } else {
            queue.write_buffer(&self.slots[index].0, 0, bytemuck::bytes_of(value));
        }
        self.slots[index].1.clone()
    }

    /// Makes every slot free again, once the frame that used them has been submitted.
    pub(super) fn rewind(&mut self) {
        self.next = 0;
    }
}

// The returned tuple must be handed back via `return_pooled_texture` once the frame's GPU work is recorded.
pub(super) fn take_pooled_texture(
    device: &wgpu::Device,
    pool: &mut Vec<(
        u32,
        u32,
        wgpu::TextureFormat,
        wgpu::Texture,
        wgpu::TextureView,
    )>,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    label: &str,
    usage: wgpu::TextureUsages,
) -> (
    u32,
    u32,
    wgpu::TextureFormat,
    wgpu::Texture,
    wgpu::TextureView,
) {
    if let Some(pos) = pool
        .iter()
        .position(|(w, h, f, _, _)| *w == width && *h == height && *f == format)
    {
        return pool.swap_remove(pos);
    }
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
    (width, height, format, texture, view)
}

// Bounded to `max_per_size` entries per bucket, so memory does not grow without limit.
pub(super) fn return_pooled_texture(
    pool: &mut Vec<(
        u32,
        u32,
        wgpu::TextureFormat,
        wgpu::Texture,
        wgpu::TextureView,
    )>,
    entry: (
        u32,
        u32,
        wgpu::TextureFormat,
        wgpu::Texture,
        wgpu::TextureView,
    ),
    max_per_size: usize,
) {
    let (w, h, f, _, _) = entry;
    let count = pool
        .iter()
        .filter(|(pw, ph, pf, _, _)| *pw == w && *ph == h && *pf == f)
        .count();
    if count < max_per_size {
        pool.push(entry);
    }
}

// Rounded up to a multiple of 64, so pool textures are reused across subpixel-layout variations that produce slightly different exact dimensions.
pub(super) fn bucket_size(size: u32) -> u32 {
    const B: u32 = 64;
    size.div_ceil(B) * B
}

pub(super) struct PooledTexture {
    pub(super) msaa_texture: wgpu::Texture,
    pub(super) msaa_view: wgpu::TextureView,
    pub(super) resolve_texture: wgpu::Texture,
    pub(super) resolve_view: wgpu::TextureView,
    // Physical pixel dimensions of the bucket this texture was allocated for.
    pub(super) bucket_width: u32,
    pub(super) bucket_height: u32,
}

/// The MSAA and resolve pair for a layer at `bucket_w`×`bucket_h`: reused from `pool` when it holds a matching bucket, freshly created when it does not.
///
/// Takes the pool by reference rather than reading it off the renderer, so the layer pool and the shadow capture pool — which asked the same question in the same twenty-two lines — can both call it.
pub(super) fn take_layer_textures(
    pool: &mut Vec<PooledTexture>,
    pipeline: &crate::primitives::layer::LayerPipeline,
    device: &wgpu::Device,
    bucket_w: u32,
    bucket_h: u32,
) -> (
    wgpu::Texture,
    wgpu::TextureView,
    wgpu::Texture,
    wgpu::TextureView,
) {
    match pool
        .iter()
        .position(|p| p.bucket_width == bucket_w && p.bucket_height == bucket_h)
    {
        Some(pos) => {
            let p = pool.remove(pos);
            (
                p.msaa_texture,
                p.msaa_view,
                p.resolve_texture,
                p.resolve_view,
            )
        }
        None => pipeline.create_layer_textures(device, bucket_w, bucket_h),
    }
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
