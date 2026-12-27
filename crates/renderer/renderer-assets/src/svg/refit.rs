//! Re-fitting a baked display list to the box it is actually drawn in.

use std::sync::Arc;

use geometry_core::{Rect, Transform};

use super::{ArtworkStroke, VectorCommand};
use crate::image::apply_tint_premultiplied;
use renderer_core::{Color, DrawCommand, ImageData, ImageFill, Paint, PathStyle, Raster, Stroke};

/// Fits a vector display list to its box (`p' = (p.x * sx + dx, p.y * sy + dy)`).
///
/// The list lives in intrinsic viewBox space with original colors and stroke widths; here it is scaled/translated into widget space, recolored where `tint` is set, and its strokes drawn as `stroke` says. `sx == sy` for `contain`/`cover` (uniform); `object-fit: fill` passes `sx != sy` to stretch to the box.
pub(super) fn refit_vector(
    drawn: &[VectorCommand],
    (sx, sy): (f32, f32),
    (dx, dy): (f32, f32),
    tint: Option<Color>,
    stroke: ArtworkStroke,
) -> Vec<DrawCommand> {
    let paint = |paint: Paint| refit_paint(paint, sx, sy, dx, dy, tint);
    drawn
        .iter()
        .map(|cmd| match cmd {
            VectorCommand::Path { data, style, unit } => DrawCommand::Path {
                data: Arc::new(data.refit_xy(sx, sy, dx, dy)),
                style: Arc::new(PathStyle {
                    fill: style.fill.map(paint),
                    stroke: style.stroke.map(|own| Stroke {
                        paint: paint(own.paint),
                        ..refit_stroke(own, *unit, mean_scale(sx, sy), stroke)
                    }),
                    shadow: style.shadow,
                    fill_rule: style.fill_rule,
                }),
            },
            VectorCommand::PushLayer { .. } | VectorCommand::PopLayer => cmd.to_draw(),
        })
        .collect()
}

// A stroke width is a scalar with no anisotropic form, so under a non-uniform scale it takes the geometric-mean scale, the `sqrt(det)` of the fit.
fn mean_scale(sx: f32, sy: f32) -> f32 {
    (sx * sy).abs().sqrt()
}

/// `own`, of a path whose drawn unit is `unit` long, in artwork fitted at `scale`: its width and dashes grow with the artwork, or are the pixels their numbers say.
fn refit_stroke(own: Stroke, unit: f32, scale: f32, stroke: ArtworkStroke) -> Stroke {
    let (own_scale, given_scale) = match stroke.in_pixels {
        true if unit > 0.0 => (1.0 / unit, 1.0),
        true => (0.0, 1.0),
        false => (scale, unit * scale),
    };
    Stroke {
        width: match stroke.width {
            Some(width) => width * given_scale,
            None => own.width * own_scale,
        },
        dash: own.dash.and_then(|dash| dash.scaled(own_scale)),
        ..own
    }
}

fn refit_paint(paint: Paint, sx: f32, sy: f32, dx: f32, dy: f32, tint: Option<Color>) -> Paint {
    if let Some(tint) = tint {
        // Replace the paint with a solid whose alpha is its effective opacity times the tint alpha. For a gradient that is the first stop's alpha, exact when stop opacities are 1.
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

/// Draws a baked raster into the letterboxed content rect. The bitmap keeps its baked resolution; a tint multiplies a fresh copy of its premultiplied pixels, as the fallback of artwork parsed at run time does.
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
