//! Rounded, bordered and shadowed boxes.

use std::collections::HashMap;

use geometry_core::Rect;
use renderer_core::{BorderRadius, RectStyle, Shadow};

use crate::primitives::image::{ShadowCache, ShadowCacheKey};
use crate::primitives::{PendingShadow, fill_to_paint};

pub(crate) fn build_rect_path(rect: Rect, radius: BorderRadius) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    push_rect_path(&mut pb, rect, radius);
    pb.finish()
}

/// Appends the box's outline as one closed subpath, or nothing at all if it has no area.
///
/// Separate from [`build_rect_path`] so a border can put its outer and inner outlines in the *same* path and let the even-odd rule punch one out of the other.
fn push_rect_path(pb: &mut tiny_skia::PathBuilder, rect: Rect, radius: BorderRadius) {
    let x = rect.x;
    let y = rect.y;
    let w = rect.width;
    let h = rect.height;

    // A box with no area has no path, and neither branch below works that out. `Rect::from_xywh` refuses a negative side, not a zero one, and the rounded case clamps its radii and emits a bare line. Either way tiny_skia declines to fill it and warns once per frame while the box stays flat.
    if !(w > 0.0 && h > 0.0) {
        return;
    }

    if radius.is_zero() {
        if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w, h) {
            pb.push_rect(r);
        }
        return;
    }

    let tl = radius.top_left.min(w / 2.0).min(h / 2.0);
    let tr = radius.top_right.min(w / 2.0).min(h / 2.0);
    let br = radius.bottom_right.min(w / 2.0).min(h / 2.0);
    let bl = radius.bottom_left.min(w / 2.0).min(h / 2.0);

    let (right, bottom) = (x + w, y + h);
    pb.move_to(x + tl, y);
    push_corner(pb, (right - tr, y), (right, y), (right, y + tr));
    push_corner(
        pb,
        (right, bottom - br),
        (right, bottom),
        (right - br, bottom),
    );
    push_corner(pb, (x + bl, bottom), (x, bottom), (x, bottom - bl));
    push_corner(pb, (x, y + tl), (x, y), (x + tl, y));
    pb.close();
}

/// How far, in pixels, the lines a corner is drawn with may stand from its curve.
const CORNER_TOLERANCE: f32 = 0.02;

/// Goes on to `from` and rounds `corner` to `to`, in lines.
///
/// Lines rather than a curve, because the rasterizer steps along a curve anew where the edge of its buffer cuts it: a corner repainted in part would not be the one drawn whole, where a line cut short is the same line.
fn push_corner(
    pb: &mut tiny_skia::PathBuilder,
    from: (f32, f32),
    corner: (f32, f32),
    to: (f32, f32),
) {
    pb.line_to(from.0, from.1);
    let radius = (to.0 - from.0).abs();
    let turn = std::f32::consts::FRAC_PI_2;
    let steps = (turn * (radius / (8.0 * CORNER_TOLERANCE)).sqrt()).ceil() as u32;
    for step in 1..steps {
        let (sin, cos) = (turn * step as f32 / steps as f32).sin_cos();
        let along = |from: f32, corner: f32, to: f32| {
            corner + (from - corner) * (1.0 - sin) + (to - corner) * (1.0 - cos)
        };
        pb.line_to(along(from.0, corner.0, to.0), along(from.1, corner.1, to.1));
    }
    pb.line_to(to.0, to.1);
}

/// The border as one filled ring: the box's own outline with its inner edge punched out of it under the even-odd rule.
///
/// One path rather than one stroke per side, and that is what makes the partial cases fall out instead of needing to be handled. A side of zero leaves the two outlines coincident there, so the ring has no area along it and covers nothing — no seam to hide, no mask to intersect. A corner where two thicknesses meet tapers between them, rather than being painted twice by two strokes that overlap.
fn build_border_path(
    rect: Rect,
    radius: BorderRadius,
    widths: [f32; 4],
) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    push_rect_path(&mut pb, rect, radius);
    // No interior means the border swallowed the box, so the outer outline is the whole of it.
    if let Some((inner, inner_radius)) = renderer_core::border_inner_shape(rect, radius, widths) {
        push_rect_path(&mut pb, inner, inner_radius);
    }
    pb.finish()
}

/// `rect` out to quarters of a pixel, so shadows a hair apart share one cached blur and none reaches a pixel its own box would not.
fn on_steps(rect: Rect) -> Rect {
    const STEPS: f32 = 4.0;
    let (x, y) = (
        (rect.x * STEPS).floor() / STEPS,
        (rect.y * STEPS).floor() / STEPS,
    );
    Rect::new(
        x,
        y,
        ((rect.x + rect.width) * STEPS).ceil() / STEPS - x,
        ((rect.y + rect.height) * STEPS).ceil() / STEPS - y,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_rect_shadow(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    rect: Rect,
    painted: Rect,
    shadow: Shadow,
    radius: BorderRadius,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
    shadow_cache: &mut ShadowCache,
    pending_shadows: &mut HashMap<ShadowCacheKey, PendingShadow>,
    recent_shadow: &mut Option<(ShadowCacheKey, u32, u32)>,
    synchronous_shadows: bool,
    blur_scratch: &mut Vec<u8>,
) {
    let spread = shadow.spread;

    let shadow_rect = on_steps(Rect::new(
        rect.x + shadow.offset_x - spread,
        rect.y + shadow.offset_y - spread,
        rect.width + 2.0 * spread,
        rect.height + 2.0 * spread,
    ));

    let padding = renderer_core::ShadowLayout::compute(
        shadow.blur_radius,
        shadow_rect.x,
        shadow_rect.x + shadow_rect.width,
        shadow_rect.y,
        shadow_rect.y + shadow_rect.height,
        1.0,
    )
    .padding;
    let shadow_radius = BorderRadius {
        top_left: (radius.top_left + spread).max(0.0),
        top_right: (radius.top_right + spread).max(0.0),
        bottom_right: (radius.bottom_right + spread).max(0.0),
        bottom_left: (radius.bottom_left + spread).max(0.0),
    };

    let tmp_x = (shadow_rect.x - padding as f32).floor() as i32;
    let tmp_y = (shadow_rect.y - padding as f32).floor() as i32;
    let tmp_w = (shadow_rect.width + 2.0 * padding as f32).ceil() as u32 + 1;
    let tmp_h = (shadow_rect.height + 2.0 * padding as f32).ceil() as u32 + 1;
    if tmp_w == 0 || tmp_h == 0 {
        return;
    }

    let local_rect = Rect::new(
        shadow_rect.x - tmp_x as f32,
        shadow_rect.y - tmp_y as f32,
        shadow_rect.width,
        shadow_rect.height,
    );
    let q_blur = crate::primitives::quantize_blur(shadow.blur_radius);
    let [cr, cg, cb, ca] = shadow.color.to_rgba8();
    let color_rgba8 = u32::from_le_bytes([cr, cg, cb, ca]);
    let cache_key: crate::primitives::image::ShadowCacheKey = (
        [
            local_rect.x,
            local_rect.y,
            local_rect.width,
            local_rect.height,
        ]
        .map(f32::to_bits),
        q_blur.to_bits(),
        color_rgba8,
        [
            shadow_radius.top_left,
            shadow_radius.top_right,
            shadow_radius.bottom_right,
            shadow_radius.bottom_left,
        ]
        .map(f32::to_bits),
    );

    // The shadow shape depends only on Copy data, so the same closure body runs inline or on a worker thread.
    let shadow_color = shadow.color;
    let draw_shadow = move |tmp_pmap: &mut tiny_skia::Pixmap| {
        if let Some(path) = build_rect_path(local_rect, shadow_radius) {
            let mut paint = tiny_skia::Paint::default();
            paint.set_color(crate::primitives::to_skia_color(shadow_color));
            paint.anti_alias = true;
            tmp_pmap.fill_path(
                &path,
                &paint,
                tiny_skia::FillRule::Winding,
                tiny_skia::Transform::identity(),
                None,
            );
        }
    };

    crate::primitives::blit_cached_shadow_async(
        pixmap,
        shadow_cache,
        pending_shadows,
        recent_shadow,
        cache_key,
        synchronous_shadows,
        painted,
        tmp_x,
        tmp_y,
        tmp_w,
        tmp_h,
        q_blur,
        blur_scratch,
        transform,
        clip,
        || (draw_shadow, draw_shadow),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_rect(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    rect: Rect,
    painted: Rect,
    style: &RectStyle,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
    shadow_cache: &mut ShadowCache,
    pending_shadows: &mut HashMap<ShadowCacheKey, PendingShadow>,
    recent_shadow: &mut Option<(ShadowCacheKey, u32, u32)>,
    synchronous_shadows: bool,
    blur_scratch: &mut Vec<u8>,
) {
    if let Some(shadow) = style.shadow {
        draw_rect_shadow(
            pixmap,
            rect,
            painted,
            shadow,
            style.radius,
            transform,
            clip,
            shadow_cache,
            pending_shadows,
            recent_shadow,
            synchronous_shadows,
            blur_scratch,
        );
    }

    if let Some(fill_style) = style.fill
        && let Some(path) = build_rect_path(rect, style.radius)
    {
        let paint = fill_to_paint(fill_style);
        pixmap.fill_path(&path, &paint, tiny_skia::FillRule::Winding, transform, clip);
    }

    if let Some((border_paint, widths)) = style.painted_border()
        && let Some(path) = build_border_path(rect, style.radius, widths)
    {
        let mut paint = fill_to_paint(border_paint);
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, tiny_skia::FillRule::EvenOdd, transform, clip);
    }
}

#[cfg(test)]
#[path = "rect.test.rs"]
mod tests;
