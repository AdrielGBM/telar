//! The text pipeline: glyph quads sampled from the shared atlas.

use geometry_core::{Point, Rect};
use renderer_core::{Color, Gradient, TextStyle};
use wgpu::Device;

use super::{InstancePipeline, PaintedArea};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct TextInstance {
    pub dest_rect: [f32; 4],
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    /// The color at each corner of the quad as 8-bit RGBA, the same four times for text in one ink.
    pub corners: [u32; 4],
}

impl PaintedArea for TextInstance {
    fn painted_area(&self) -> Rect {
        super::area_of(self.dest_rect)
    }
}

/// The per-surface half of drawing text: the instance buffers a frame fills, and a pipeline that bakes in this surface's format and sample count. The atlas it samples is shared — see [`crate::caches::SharedAtlas`].
pub(crate) struct TextPipeline {
    pub(crate) instances: InstancePipeline<TextInstance>,
    pub(crate) pipeline: wgpu::RenderPipeline,
    /// A handle on the shared atlas's bind group, not a second one: `wgpu`'s resources are `Arc`s, so this names the same GPU object every other renderer draws from.
    pub(crate) atlas_bind_group: wgpu::BindGroup,
}

impl TextPipeline {
    pub(crate) fn new(
        device: &Device,
        surface_format: wgpu::TextureFormat,
        layouts: &super::PassLayouts,
        cache: Option<&wgpu::PipelineCache>,
        msaa_samples: u32,
        atlas_bgl: &wgpu::BindGroupLayout,
        atlas_bind_group: wgpu::BindGroup,
    ) -> Self {
        let instances = InstancePipeline::<TextInstance>::new(device, "text", 256);

        let shader_source = [
            include_str!("viewport.wgsl"),
            include_str!("clip.wgsl"),
            include_str!("text.wgsl"),
        ]
        .concat();
        let pipeline = super::create_render_pipeline(
            device,
            "text",
            &shader_source,
            &layouts.around(&[&instances.instances_bind_group_layout, atlas_bgl]),
            &[],
            surface_format,
            msaa_samples,
            cache,
        );

        Self {
            instances,
            pipeline,
            atlas_bind_group,
        }
    }
}

/// Lays `text` out as glyph quads into `out`. A `fill` (already in physical pixels) colors each glyph drawn in the text's own ink by where its corners stand in the gradient; a glyph of a color of its own, a span's or an emoji's, keeps it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_text(
    shaper: &mut renderer_text::TextShaper,
    text: &str,
    spans: Option<&[renderer_core::Span]>,
    rect: Rect,
    style: &TextStyle,
    fill: Option<&Gradient>,
    scale_factor: f32,
    out: &mut Vec<TextInstance>,
    glyph_scratch: &mut Vec<renderer_text::GlyphInfo>,
) {
    glyph_scratch.clear();
    shaper.layout_glyphs(text, spans, rect, style, scale_factor, glyph_scratch);
    let ink = style.color.solid_color().to_array();
    out.extend(glyph_scratch.iter().map(|g| TextInstance {
        dest_rect: g.dest_rect,
        uv_min: g.uv_min,
        uv_max: g.uv_max,
        corners: match fill {
            Some(gradient) if g.color == ink => corners_in(gradient, g.dest_rect),
            _ => {
                let [r, g, b, a] = g.color;
                [packed(Color::rgba(r, g, b, a)); 4]
            }
        },
    }));
}

/// The gradient's color at each corner of `dest_rect`, in the order `vs_main` picks them: top left, top right, bottom left, bottom right. Interpolated across the quad, which is exact wherever no stop falls inside the glyph.
fn corners_in(gradient: &Gradient, [x, y, width, height]: [f32; 4]) -> [u32; 4] {
    [
        (x, y),
        (x + width, y),
        (x, y + height),
        (x + width, y + height),
    ]
    .map(|(x, y)| packed(gradient.color_at(Point::new(x, y))))
}

fn packed(color: Color) -> u32 {
    u32::from_le_bytes(color.to_rgba8())
}
