//! The image pipeline: sampled quads, batched by texture.

use wgpu::Device;

use super::{InstancePipeline, PaintedArea};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ImageInstance {
    pub dest_rect: [f32; 4],
    /// The texture coordinates at the rect's top-left corner, then how far they run across it: past 1 under [`Wrap::Repeat`] to tile, a fraction of the picture for one piece of a nine-slice.
    pub uv_rect: [f32; 4],
}

impl PaintedArea for ImageInstance {
    fn painted_area(&self) -> geometry_core::Rect {
        super::area_of(self.dest_rect)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Wrap {
    Clamp,
    Repeat,
}

/// The per-surface half of drawing images: instance buffers and a pipeline that bakes in this surface's format and sample count. The uploaded textures it samples are shared — see [`crate::caches::SharedImages`].
pub(crate) struct ImagePipeline {
    pub(crate) instances: InstancePipeline<ImageInstance>,
    pub(crate) pipeline: wgpu::RenderPipeline,
}

impl ImagePipeline {
    pub(crate) fn new(
        device: &Device,
        surface_format: wgpu::TextureFormat,
        layouts: &super::PassLayouts,
        cache: Option<&wgpu::PipelineCache>,
        msaa_samples: u32,
        texture_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let instances = InstancePipeline::<ImageInstance>::new(device, "image", 16);

        let shader_source = [
            include_str!("viewport.wgsl"),
            include_str!("clip.wgsl"),
            include_str!("image.wgsl"),
        ]
        .concat();
        let pipeline = super::create_render_pipeline(
            device,
            "image",
            &shader_source,
            &layouts.around(&[&instances.instances_bind_group_layout, texture_bgl]),
            &[],
            surface_format,
            msaa_samples,
            cache,
        );

        Self {
            instances,
            pipeline,
        }
    }
}

#[inline]
pub(crate) fn prepare_image(rect: geometry_core::Rect, uv: geometry_core::Rect) -> ImageInstance {
    ImageInstance {
        dest_rect: [rect.x, rect.y, rect.width, rect.height],
        uv_rect: [uv.x, uv.y, uv.width, uv.height],
    }
}
