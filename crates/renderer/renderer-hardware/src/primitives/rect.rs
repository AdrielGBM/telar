//! The rect pipeline: rounded, bordered and shadowed boxes drawn by an SDF in one instanced pass.

use geometry_core::{Rect, Transform};
use renderer_core::RectStyle;
use wgpu::Device;

use super::{InstancePipeline, PaintedArea, STOPS, encode_fill_style};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct RectInstance {
    pub rect: [f32; 4],
    pub radii: [f32; 4],
    pub fill_type: u32,
    pub _pad_ft: [u32; 3],
    pub fill_color: [f32; 4],
    pub grad_origin: [f32; 2],
    pub grad_stop_count: u32,
    pub _pad_g: u32,
    pub grad_map: [f32; 4],
    pub grad_positions: [f32; STOPS],
    pub grad_colors: [[f32; 4]; STOPS],
    pub stroke_color: [f32; 4],
    // `[top, right, bottom, left]`, filling exactly the slot the single width plus its three padding floats took.
    pub stroke_widths: [f32; 4],
    // Analytical SDF fast path, zeroed when there is no shadow — unlike text and path shadows, which capture, blur and composite on the CPU.
    pub shadow_color: [f32; 4],
    pub shadow_offset: [f32; 2],
    pub shadow_blur: f32,
    pub shadow_spread: f32,
    pub transform: [f32; 6],
    pub _pad_t: [f32; 2],
    // An element can carry a gradient fill and a gradient stroke, so the stroke cannot borrow the fill's slots.
    pub stroke_type: u32,
    pub _pad_st: [u32; 3],
    pub stroke_grad_origin: [f32; 2],
    pub stroke_grad_stop_count: u32,
    pub _pad_sg: u32,
    pub stroke_grad_map: [f32; 4],
    pub stroke_grad_positions: [f32; STOPS],
    pub stroke_grad_colors: [[f32; 4]; STOPS],
}

// The quad `vs_main` in rect.wgsl draws: the transformed rect's bounds widened by the shadow, with the border and the anti-aliased edge both inside it.
impl PaintedArea for RectInstance {
    fn painted_area(&self) -> Rect {
        let [a, b, c, d, e, f] = self.transform;
        let [x0, y0, width, height] = self.rect;
        let (x1, y1) = (x0 + width, y0 + height);
        let (mut left, mut top, mut right, mut bottom) = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
            .into_iter()
            .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f))
            .fold(
                (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
                |(l, t, r, btm), (x, y)| (l.min(x), t.min(y), r.max(x), btm.max(y)),
            );
        if self.shadow_color[3] > 0.0 {
            let reach = self.shadow_blur * 2.0 + self.shadow_spread;
            let [sx, sy] = self.shadow_offset;
            left = left.min(left + sx) - reach;
            top = top.min(top + sy) - reach;
            right = right.max(right + sx) + reach;
            bottom = bottom.max(bottom + sy) + reach;
        }
        Rect::new(left, top, right - left, bottom - top)
    }
}

pub(crate) struct RectPipeline {
    pub(crate) instances: InstancePipeline<RectInstance>,
    pub(crate) pipeline: wgpu::RenderPipeline,
}

impl RectPipeline {
    pub(crate) fn new(
        device: &Device,
        surface_format: wgpu::TextureFormat,
        layouts: &super::PassLayouts,
        cache: Option<&wgpu::PipelineCache>,
        msaa_samples: u32,
    ) -> Self {
        let instances = InstancePipeline::<RectInstance>::new(device, "rect", 256);

        let shader_source = [
            include_str!("viewport.wgsl"),
            include_str!("clip.wgsl"),
            include_str!("rect.wgsl"),
        ]
        .concat();
        let pipeline = super::create_render_pipeline(
            device,
            "rect",
            &shader_source,
            &layouts.around(&[&instances.instances_bind_group_layout]),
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
pub(crate) fn prepare_rect(rect: Rect, style: &RectStyle, matrix: Transform) -> RectInstance {
    let encoded = style
        .fill
        .as_ref()
        .map(|fill| encode_fill_style(fill, matrix))
        .unwrap_or_else(super::EncodedFill::none);

    // Encoded like the fill, so a gradient stroke keeps its whole ramp instead of collapsing to its first stop.
    let (stroke, stroke_widths) = match style.painted_border() {
        Some((paint, widths)) => (encode_fill_style(&paint, matrix), widths),
        None => (super::EncodedFill::none(), [0.0; 4]),
    };
    let stroke_color = stroke.fill_color;

    let (shadow_color, shadow_offset, shadow_blur, shadow_spread) = match style.shadow {
        Some(s) => (
            s.color.to_array(),
            [s.offset_x, s.offset_y],
            s.blur_radius,
            s.spread,
        ),
        None => ([0.0f32; 4], [0.0f32; 2], 0.0f32, 0.0f32),
    };

    // The SDF degenerates past radius = min(w, h) / 2, so clamping there keeps an oversized radius identical on both backends.
    let max_r = (rect.width.min(rect.height) * 0.5).max(0.0);
    RectInstance {
        rect: [rect.x, rect.y, rect.width, rect.height],
        radii: [
            style.radius.top_left.min(max_r),
            style.radius.top_right.min(max_r),
            style.radius.bottom_right.min(max_r),
            style.radius.bottom_left.min(max_r),
        ],
        fill_type: encoded.fill_type,
        _pad_ft: [0; 3],
        fill_color: encoded.fill_color,
        grad_origin: encoded.grad_origin,
        grad_stop_count: encoded.grad_stop_count,
        _pad_g: 0,
        grad_map: encoded.grad_map,
        grad_positions: encoded.grad_positions,
        grad_colors: encoded.grad_colors,
        stroke_color,
        stroke_widths,
        shadow_color,
        shadow_offset,
        shadow_blur,
        shadow_spread,
        transform: matrix.to_array(),
        _pad_t: [0.0; 2],
        stroke_type: stroke.fill_type,
        _pad_st: [0; 3],
        stroke_grad_origin: stroke.grad_origin,
        stroke_grad_stop_count: stroke.grad_stop_count,
        _pad_sg: 0,
        stroke_grad_map: stroke.grad_map,
        stroke_grad_positions: stroke.grad_positions,
        stroke_grad_colors: stroke.grad_colors,
    }
}
