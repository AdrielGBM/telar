//! The line pipeline: stroked segments as instanced quads.

use geometry_core::{Point, Rect, Transform};
use renderer_core::{LineCap, Stroke};
use wgpu::Device;

use super::{InstancePipeline, PaintedArea, STOPS};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LineInstance {
    pub p1: [f32; 2],
    pub p2: [f32; 2],
    pub color: [f32; 4],
    pub width: f32,
    pub cap: f32,
    pub _pad: [f32; 2],
    // As on `RectInstance`: `color` carries a solid stroke, these carry a gradient one.
    pub paint_type: u32,
    pub _pad_pt: [u32; 3],
    pub grad_origin: [f32; 2],
    pub grad_stop_count: u32,
    pub _pad_g: u32,
    pub grad_map: [f32; 4],
    pub grad_positions: [f32; STOPS],
    pub grad_colors: [[f32; 4]; STOPS],
}

// The anti-aliasing fringe `vs_main` in line.wgsl widens the quad by on every side.
const AA: f32 = 1.0;

/// What the quad of a line `width` wide from `p1` to `p2` covers.
fn quad_area(p1: Point, p2: Point, width: f32) -> Rect {
    let (dx, dy) = (p2.x - p1.x, p2.y - p1.y);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if len < 0.0001 {
        (1.0, 0.0)
    } else {
        (dx / len, dy / len)
    };
    // A corner of the quad lies `half` along the segment and `half` across it, so on either axis it reaches `half * (|ux| + |uy|)` past the endpoints.
    let reach = (width * 0.5 + AA) * (ux.abs() + uy.abs());
    let (left, top) = (p1.x.min(p2.x) - reach, p1.y.min(p2.y) - reach);
    let (right, bottom) = (p1.x.max(p2.x) + reach, p1.y.max(p2.y) + reach);
    Rect::new(left, top, right - left, bottom - top)
}

/// What a line from `p1` to `p2` paints under `matrix`, whole or in dashes.
pub(crate) fn line_area(p1: Point, p2: Point, style: &Stroke, matrix: Transform) -> Rect {
    quad_area(
        matrix.apply(p1),
        matrix.apply(p2),
        style.width * matrix.scale(),
    )
}

impl PaintedArea for LineInstance {
    fn painted_area(&self) -> Rect {
        let [p1, p2] = [self.p1, self.p2].map(|[x, y]| Point::new(x, y));
        quad_area(p1, p2, self.width)
    }
}

pub(crate) struct LinePipeline {
    pub(crate) instances: InstancePipeline<LineInstance>,
    pub(crate) pipeline: wgpu::RenderPipeline,
}

impl LinePipeline {
    pub(crate) fn new(
        device: &Device,
        surface_format: wgpu::TextureFormat,
        layouts: &super::PassLayouts,
        cache: Option<&wgpu::PipelineCache>,
        msaa_samples: u32,
    ) -> Self {
        let instances = InstancePipeline::<LineInstance>::new(device, "line", 256);

        let shader_source = [
            include_str!("viewport.wgsl"),
            include_str!("clip.wgsl"),
            include_str!("line.wgsl"),
        ]
        .concat();
        let pipeline = super::create_render_pipeline(
            device,
            "line",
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
/// `p1`/`p2` arrive already transformed into world space; `matrix` is that same transform, needed here to place a gradient's endpoints in the space the fragment shader samples in and for the size it makes the width.
pub(crate) fn prepare_line(p1: Point, p2: Point, style: Stroke, matrix: Transform) -> LineInstance {
    let cap = match style.cap {
        LineCap::Butt => 0.0f32,
        LineCap::Round => 1.0f32,
        LineCap::Square => 2.0f32,
    };
    let paint = super::encode_fill_style(&style.paint, matrix);
    LineInstance {
        p1: [p1.x, p1.y],
        p2: [p2.x, p2.y],
        color: paint.fill_color,
        width: style.width * matrix.scale(),
        cap,
        _pad: [0.0; 2],
        paint_type: paint.fill_type,
        _pad_pt: [0; 3],
        grad_origin: paint.grad_origin,
        grad_stop_count: paint.grad_stop_count,
        _pad_g: 0,
        grad_map: paint.grad_map,
        grad_positions: paint.grad_positions,
        grad_colors: paint.grad_colors,
    }
}
