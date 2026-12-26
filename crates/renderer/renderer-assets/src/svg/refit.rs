//! Re-fitting a baked display list to the box it is actually drawn in.

use std::sync::Arc;

use geometry_core::{Rect, Transform};

use super::VectorCommand;
use crate::image::apply_tint_premultiplied;
use renderer_core::{Color, DrawCommand, ImageData, ImageFill, Paint, PathStyle, Raster, Stroke};

/// Re-applies the runtime fit (`p' = (p.x * sx + dx, p.y * sy + dy)`) to a baked vector display list.
///
/// The baked list lives in intrinsic viewBox space with original colors and stroke widths; here it is scaled/translated into widget space and, when `tint` or `stroke` is set, recolored or restroked exactly as the dynamic path would. `sx == sy` for `contain`/`cover` (uniform); `object-fit: fill` passes `sx != sy` to stretch to the box.
pub(super) fn refit_vector(
    baked: &[VectorCommand],
    sx: f32,
    sy: f32,
    dx: f32,
    dy: f32,
    tint: Option<Color>,
    stroke: Option<f32>,
) -> Vec<DrawCommand> {
    baked
        .iter()
        .map(|cmd| match cmd {
            VectorCommand::Path { data, style, unit } => DrawCommand::Path {
                data: Arc::new(data.refit_xy(sx, sy, dx, dy)),
                style: Arc::new(refit_style(
                    style,
                    sx,
                    sy,
                    dx,
                    dy,
                    tint,
                    stroke.map(|width| width * unit),
                )),
            },
            VectorCommand::PushLayer { .. } | VectorCommand::PopLayer => cmd.to_draw(),
        })
        .collect()
}

// A stroke width is a scalar with no anisotropic form, so under a non-uniform scale it takes the geometric-mean scale. That equals `sqrt(det)` of the fit, which is what the dynamic path computes, so baked and dynamic stay bit-exact even for `fill`.
fn mean_scale(sx: f32, sy: f32) -> f32 {
    (sx * sy).abs().sqrt()
}

fn refit_style(
    style: &PathStyle,
    sx: f32,
    sy: f32,
    dx: f32,
    dy: f32,
    tint: Option<Color>,
    stroke_width: Option<f32>,
) -> PathStyle {
    PathStyle {
        fill: style.fill.map(|p| refit_paint(p, sx, sy, dx, dy, tint)),
        stroke: style.stroke.map(|st| {
            let width = stroke_width.unwrap_or(st.width);
            refit_stroke(Stroke { width, ..st }, sx, sy, dx, dy, tint)
        }),
        shadow: style.shadow,
        fill_rule: style.fill_rule,
    }
}

fn refit_stroke(stroke: Stroke, sx: f32, sy: f32, dx: f32, dy: f32, tint: Option<Color>) -> Stroke {
    Stroke {
        paint: refit_paint(stroke.paint, sx, sy, dx, dy, tint),
        width: stroke.width * mean_scale(sx, sy),
        cap: stroke.cap,
        join: stroke.join,
        dash: stroke.dash.and_then(|dash| dash.scaled(mean_scale(sx, sy))),
    }
}

fn refit_paint(paint: Paint, sx: f32, sy: f32, dx: f32, dy: f32, tint: Option<Color>) -> Paint {
    if let Some(tint) = tint {
        // Mirrors `vector::convert_paint`: replace the paint with a solid whose alpha is its effective opacity times the tint alpha. For a gradient that is the first stop's alpha, exact when stop opacities are 1.
        let opacity = match paint {
            Paint::Solid(c) => c.a,
            Paint::Gradient(g) => g.stops.active().first().map_or(1.0, |st| st.color.a),
        };
        return Paint::Solid(tint.with_alpha(opacity * tint.a));
    }
    match paint {
        Paint::Solid(c) => Paint::Solid(c),
        Paint::Gradient(g) => Paint::Gradient(g.transformed(Transform {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: dx,
            f: dy,
        })),
    }
}

/// Draws a baked raster into the letterboxed content rect. The bitmap keeps its baked resolution; a tint multiplies a fresh copy of its premultiplied pixels, matching the dynamic raster fallback.
pub(super) fn refit_raster(
    image: &Arc<ImageData>,
    fitted_w: f32,
    fitted_h: f32,
    offset_x: f32,
    offset_y: f32,
    tint: Option<Color>,
) -> Vec<DrawCommand> {
    let data = match tint {
        None => Arc::clone(image),
        Some(tint) => {
            let mut pixels = image.pixels().to_vec();
            apply_tint_premultiplied(&mut pixels, tint);
            Arc::new(
                ImageData::from_premultiplied(pixels, image.width(), image.height())
                    .expect("a baked raster holds its pixels"),
            )
        }
    };
    vec![DrawCommand::Image {
        data,
        rect: Rect::new(offset_x, offset_y, fitted_w, fitted_h),
        raster: Raster::Smooth,
        fill: ImageFill::Stretch,
    }]
}
