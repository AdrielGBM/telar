//! Blitting glyph alpha masks, and the color-emoji path beside them.

use std::hash::{Hash, Hasher};

use geometry_core::Rect;
use renderer_cache::Cache;
use renderer_core::{Color, TextStyle};
use rustc_hash::FxHasher;

fn tint_premultiplied(pixels: &mut [u8], color: Color) {
    use wide::u32x8;
    let [r, g, b, a] = color.to_rgba8();
    let n_simd = pixels.len() / 32;
    let (simd_pixels, rest) = pixels.split_at_mut(n_simd * 32);

    // fast_div255(v, c) = (v * c + 128) >> 8, a 1-ulp approximation of v * c / 255.
    let r_splat = u32x8::splat(r as u32);
    let g_splat = u32x8::splat(g as u32);
    let b_splat = u32x8::splat(b as u32);
    let a_splat = u32x8::splat(a as u32);
    let bias = u32x8::splat(128);

    for chunk in simd_pixels.as_chunks_mut::<32>().0 {
        let rv = u32x8::from([
            chunk[0] as u32,
            chunk[4] as u32,
            chunk[8] as u32,
            chunk[12] as u32,
            chunk[16] as u32,
            chunk[20] as u32,
            chunk[24] as u32,
            chunk[28] as u32,
        ]);
        let gv = u32x8::from([
            chunk[1] as u32,
            chunk[5] as u32,
            chunk[9] as u32,
            chunk[13] as u32,
            chunk[17] as u32,
            chunk[21] as u32,
            chunk[25] as u32,
            chunk[29] as u32,
        ]);
        let bv = u32x8::from([
            chunk[2] as u32,
            chunk[6] as u32,
            chunk[10] as u32,
            chunk[14] as u32,
            chunk[18] as u32,
            chunk[22] as u32,
            chunk[26] as u32,
            chunk[30] as u32,
        ]);
        let av = u32x8::from([
            chunk[3] as u32,
            chunk[7] as u32,
            chunk[11] as u32,
            chunk[15] as u32,
            chunk[19] as u32,
            chunk[23] as u32,
            chunk[27] as u32,
            chunk[31] as u32,
        ]);

        let rv: [u32; 8] = ((rv * r_splat + bias) >> u32x8::splat(8)).into();
        let gv: [u32; 8] = ((gv * g_splat + bias) >> u32x8::splat(8)).into();
        let bv: [u32; 8] = ((bv * b_splat + bias) >> u32x8::splat(8)).into();
        let av: [u32; 8] = ((av * a_splat + bias) >> u32x8::splat(8)).into();

        for i in 0..8usize {
            chunk[i * 4] = rv[i] as u8;
            chunk[i * 4 + 1] = gv[i] as u8;
            chunk[i * 4 + 2] = bv[i] as u8;
            chunk[i * 4 + 3] = av[i] as u8;
        }
    }

    for chunk in rest.as_chunks_mut::<4>().0 {
        chunk[0] = ((chunk[0] as u32 * r as u32) / 255) as u8;
        chunk[1] = ((chunk[1] as u32 * g as u32) / 255) as u8;
        chunk[2] = ((chunk[2] as u32 * b as u32) / 255) as u8;
        chunk[3] = ((chunk[3] as u32 * a as u32) / 255) as u8;
    }
}

fn hash_text(text: &str) -> u64 {
    let mut h = FxHasher::default();
    text.hash(&mut h);
    h.finish()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextShadowCacheKey {
    pub text_hash: u64,
    pub font_size_bits: u32,
    pub texture_width: u32,
    pub texture_height: u32,
    pub shadow_color: u32,
    pub blur_radius_bits: u32,
    /// Weight, slant, alignment, line clamp, ellipsis and spacing — everything past the string itself that moves a glyph. The body raster keys on these; the shadow did not, so the same string set bold and regular, or ellipsized and whole, shared one silhouette and whichever drew first was cast under both.
    pub style_bits: u32,
}

pub(crate) type TextShadowCache = Cache<TextShadowCacheKey, tiny_skia::Pixmap>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    shaper: &mut renderer_text::TextShaper,
    text: &str,
    spans: Option<&[renderer_core::Span]>,
    rect: Rect,
    painted: Rect,
    style: &TextStyle,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
    current_clip_rect: Option<Rect>,
    blur_scratch: &mut Vec<u8>,
    text_shadow_cache: &mut TextShadowCache,
    pending_text_shadows: &mut std::collections::HashMap<
        TextShadowCacheKey,
        crate::primitives::PendingShadow,
    >,
    recent_text_shadow: &mut Option<(TextShadowCacheKey, u32, u32)>,
    synchronous_shadows: bool,
) {
    if let Some(shadow) = style.text_shadow.cast() {
        // The same ceil the shaper applies, computed here so the shadow's key and geometry are known without paying for a raster the cache may already have made unnecessary.
        let texture_width = rect.width.ceil() as u32;
        let texture_height = rect.height.ceil() as u32;
        if texture_width > 0 && texture_height > 0 {
            let shadow_layout = renderer_core::ShadowLayout::compute(
                shadow.blur_radius,
                rect.x + shadow.offset_x,
                rect.x + shadow.offset_x + texture_width as f32,
                rect.y + shadow.offset_y,
                rect.y + shadow.offset_y + texture_height as f32,
                1.0,
            );
            let padding = shadow_layout.padding;

            let shadow_x = rect.x + shadow.offset_x - padding as f32;
            let shadow_y = rect.y + shadow.offset_y - padding as f32;
            let shadow_w = texture_width as f32 + 2.0 * padding as f32 + 2.0;
            let shadow_h = texture_height as f32 + 2.0 * padding as f32 + 2.0;
            if renderer_core::culling::overlaps(
                shadow_x + transform.tx,
                shadow_y + transform.ty,
                shadow_w,
                shadow_h,
                current_clip_rect,
            ) {
                let q_blur = crate::primitives::quantize_blur(shadow.blur_radius);
                let [sr, sg, sb, sa] = shadow.color.to_rgba8();
                let shadow_key = TextShadowCacheKey {
                    text_hash: hash_text(text),
                    font_size_bits: style.font_size.to_bits(),
                    texture_width,
                    texture_height,
                    shadow_color: u32::from_le_bytes([sr, sg, sb, sa]),
                    blur_radius_bits: q_blur.to_bits(),
                    style_bits: renderer_text::text_style_bits(style),
                };

                let tmp_w = texture_width + 2 * padding as u32 + 2;
                let tmp_h = texture_height + 2 * padding as u32 + 2;
                let shadow_color = shadow.color;

                // The shadow shape is the tinted alpha texture, needing only the `Send` alpha buffer and Copy params, so a large text shadow can be blurred on a worker thread.
                let draw_text_shadow = move |tmp_pmap: &mut tiny_skia::Pixmap, alpha: &[u8]| {
                    let mut shadow_pixels = alpha.to_vec();
                    tint_premultiplied(&mut shadow_pixels, shadow_color);
                    if let Some(size) = tiny_skia::IntSize::from_wh(texture_width, texture_height)
                        && let Some(src) = tiny_skia::Pixmap::from_vec(shadow_pixels, size)
                    {
                        tmp_pmap.draw_pixmap(
                            padding,
                            padding,
                            src.as_ref(),
                            &tiny_skia::PixmapPaint {
                                blend_mode: tiny_skia::BlendMode::SourceOver,
                                ..Default::default()
                            },
                            tiny_skia::Transform::identity(),
                            None,
                        );
                    }
                };

                crate::primitives::blit_cached_shadow_async(
                    pixmap,
                    text_shadow_cache,
                    pending_text_shadows,
                    recent_text_shadow,
                    shadow_key,
                    synchronous_shadows,
                    painted,
                    rect.x as i32 + shadow.offset_x as i32 - padding,
                    rect.y as i32 + shadow.offset_y as i32 - padding,
                    tmp_w,
                    tmp_h,
                    q_blur,
                    blur_scratch,
                    transform,
                    clip,
                    // Behind the cache lookup, because the blurred pixmap it feeds is the thing worth keeping — once that is cached the mask is an intermediate nothing reads again.
                    || {
                        let (alpha, _, _) = shaper.rasterize_alpha(text, rect, style);
                        let async_alpha = alpha.clone();
                        (
                            move |tmp_pmap: &mut tiny_skia::Pixmap| {
                                draw_text_shadow(tmp_pmap, &alpha)
                            },
                            move |tmp_pmap: &mut tiny_skia::Pixmap| {
                                draw_text_shadow(tmp_pmap, &async_alpha)
                            },
                        )
                    },
                );
            }

            if renderer_core::culling::overlaps(
                rect.x + transform.tx,
                rect.y + transform.ty,
                rect.width,
                rect.height,
                current_clip_rect,
            ) {
                draw_underlines(pixmap, shaper, text, spans, rect, style, transform, clip);
                blit_body(pixmap, shaper, text, spans, rect, style, transform, clip);
            }
        }

        draw_colr_fallback(pixmap, shaper, text, rect, style, transform, clip);
        return;
    }

    if !renderer_core::culling::overlaps(
        rect.x + transform.tx,
        rect.y + transform.ty,
        rect.width,
        rect.height,
        current_clip_rect,
    ) {
        return;
    }

    draw_underlines(pixmap, shaper, text, spans, rect, style, transform, clip);
    blit_body(pixmap, shaper, text, spans, rect, style, transform, clip);
    draw_colr_fallback(pixmap, shaper, text, rect, style, transform, clip);
}

/// Fills the underlines the style asks for, beneath the glyphs as a document paints them, from the same whole-pixel origin [`blit_body`] puts the glyphs at.
#[allow(clippy::too_many_arguments)]
fn draw_underlines(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    shaper: &mut renderer_text::TextShaper,
    text: &str,
    spans: Option<&[renderer_core::Span]>,
    rect: Rect,
    style: &TextStyle,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
) {
    let origin = Rect::new(
        rect.x as i32 as f32,
        rect.y as i32 as f32,
        rect.width,
        rect.height,
    );
    for underline in shaper.decorations(text, spans, origin, style, 1.0) {
        let r = underline.rect;
        if let Some(area) = tiny_skia::Rect::from_xywh(r.x, r.y, r.width, r.height) {
            pixmap.fill_rect(
                area,
                &crate::primitives::fill_to_paint(underline.paint),
                transform,
                clip,
            );
        }
    }
}

/// Blits the text body at `rect` from the shaper's raster.
///
/// Straight from the shaper's bytes, with no pixmap of its own: `PixmapRef` borrows them, because a second cache here would double what every cached label costs and, outside the shaper's byte budget and admission rule, keep the strings that admission decided were not worth keeping.
#[allow(clippy::too_many_arguments)]
fn blit_body(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    shaper: &mut renderer_text::TextShaper,
    text: &str,
    spans: Option<&[renderer_core::Span]>,
    rect: Rect,
    style: &TextStyle,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
) {
    if let renderer_core::Paint::Gradient(gradient) = style.color {
        blit_gradient_body(
            pixmap, shaper, text, spans, rect, style, gradient, transform, clip,
        );
        return;
    }
    // `rasterize`, not `rasterize_alpha` plus tint, so color emoji keep their own colors.
    let (pixels, width, height) = shaper.rasterize(text, spans, rect, style);
    let Some(src) = tiny_skia::PixmapRef::from_bytes(&pixels, width, height) else {
        return;
    };
    pixmap.draw_pixmap(
        rect.x as i32,
        rect.y as i32,
        src,
        &tiny_skia::PixmapPaint {
            blend_mode: tiny_skia::BlendMode::SourceOver,
            ..Default::default()
        },
        transform,
        clip,
    );
}

/// Blits the text body filled with `gradient`: the gradient laid over the text's block, kept only where the glyphs cover it, the way a document clips a background to its text.
#[allow(clippy::too_many_arguments)]
fn blit_gradient_body(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    shaper: &mut renderer_text::TextShaper,
    text: &str,
    spans: Option<&[renderer_core::Span]>,
    rect: Rect,
    style: &TextStyle,
    gradient: renderer_core::Gradient,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
) {
    let coverage_style = TextStyle {
        color: renderer_core::Paint::Solid(Color::WHITE),
        ..style.clone()
    };
    let (pixels, width, height) = shaper.rasterize(text, spans, rect, &coverage_style);
    let (Some(coverage), Some(mut filled)) = (
        tiny_skia::PixmapRef::from_bytes(&pixels, width, height),
        tiny_skia::Pixmap::new(width, height),
    ) else {
        return;
    };
    let (x, y) = (rect.x as i32, rect.y as i32);
    let local = gradient.transformed(geometry_core::Transform::translate(-x as f32, -y as f32));
    if let Some(area) = tiny_skia::Rect::from_xywh(0.0, 0.0, width as f32, height as f32) {
        filled.fill_rect(
            area,
            &crate::primitives::fill_to_paint(renderer_core::Paint::Gradient(local)),
            tiny_skia::Transform::identity(),
            None,
        );
    }
    filled.draw_pixmap(
        0,
        0,
        coverage,
        &tiny_skia::PixmapPaint {
            blend_mode: tiny_skia::BlendMode::DestinationIn,
            ..Default::default()
        },
        tiny_skia::Transform::identity(),
        None,
    );
    pixmap.draw_pixmap(
        x,
        y,
        filled.as_ref(),
        &tiny_skia::PixmapPaint {
            blend_mode: tiny_skia::BlendMode::SourceOver,
            ..Default::default()
        },
        transform,
        clip,
    );
}

/// Renders COLR v1 color glyphs that swash cannot rasterize. swash returns `None` for these glyphs, so `Buffer::draw` omits them; we re-rasterize via skrifa + tiny-skia and blit them on top.
fn draw_colr_fallback(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    shaper: &mut renderer_text::TextShaper,
    text: &str,
    rect: Rect,
    style: &TextStyle,
    transform: tiny_skia::Transform,
    clip: Option<&tiny_skia::Mask>,
) {
    let mut colr_glyphs: Vec<renderer_text::ColrGlyph> = Vec::new();
    shaper.collect_colr_glyphs(text, rect, style, &mut colr_glyphs);
    if !colr_glyphs.is_empty() {
        crate::primitives::colr::draw_colr_glyphs(pixmap, &colr_glyphs, shaper, transform, clip);
    }
}
