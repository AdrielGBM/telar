//! Content hashing for draw commands, used to tell an unchanged frame from a new one.

use std::hash::{Hash, Hasher};

use rustc_hash::FxHasher;

use crate::style_pool::{
    hash_declared, hash_path_style, hash_rect_style, hash_stroke, hash_text_style,
};
use crate::{DrawCommand, Span};

/// Feeds a command list into `h`, hashing by content so a rebuilt but identical frame hashes the same.
pub fn hash_draw_commands_into<H: Hasher>(cmds: &[DrawCommand], h: &mut H) {
    cmds.len().hash(h);
    for cmd in cmds {
        match cmd {
            DrawCommand::Rect { rect, style } => {
                0u8.hash(h);
                rect.x.to_bits().hash(h);
                rect.y.to_bits().hash(h);
                rect.width.to_bits().hash(h);
                rect.height.to_bits().hash(h);
                hash_rect_style(style).hash(h);
            }
            DrawCommand::Text {
                text,
                spans,
                rect,
                style,
            } => {
                1u8.hash(h);
                text.as_bytes().hash(h);
                // Uniform text hashes exactly as it did before spans existed, keeping the frame hash stable.
                if let Some(spans) = spans {
                    10u8.hash(h);
                    hash_spans_into(spans, h);
                }
                rect.x.to_bits().hash(h);
                rect.y.to_bits().hash(h);
                rect.width.to_bits().hash(h);
                rect.height.to_bits().hash(h);
                hash_text_style(style).hash(h);
            }
            DrawCommand::Image {
                data,
                rect,
                raster,
                fill,
            } => {
                2u8.hash(h);
                data.id().hash(h);
                rect.x.to_bits().hash(h);
                rect.y.to_bits().hash(h);
                rect.width.to_bits().hash(h);
                rect.height.to_bits().hash(h);
                (*raster as u8).hash(h);
                hash_image_fill(fill, h);
            }
            DrawCommand::Line { p1, p2, style } => {
                3u8.hash(h);
                p1.x.to_bits().hash(h);
                p1.y.to_bits().hash(h);
                p2.x.to_bits().hash(h);
                p2.y.to_bits().hash(h);
                hash_stroke(style).hash(h);
            }
            DrawCommand::Path { data, style } => {
                4u8.hash(h);
                data.id().hash(h);
                hash_path_style(style).hash(h);
            }
            DrawCommand::PushClip { rect, radius } => {
                5u8.hash(h);
                rect.x.to_bits().hash(h);
                rect.y.to_bits().hash(h);
                rect.width.to_bits().hash(h);
                rect.height.to_bits().hash(h);
                radius.top_left.to_bits().hash(h);
                radius.top_right.to_bits().hash(h);
                radius.bottom_right.to_bits().hash(h);
                radius.bottom_left.to_bits().hash(h);
            }
            DrawCommand::PopClip => 6u8.hash(h),
            DrawCommand::PushMatrix { transform } => {
                7u8.hash(h);
                for v in transform.to_array() {
                    v.to_bits().hash(h);
                }
            }
            DrawCommand::PopMatrix => 8u8.hash(h),
            DrawCommand::PushLayer {
                opacity,
                backdrop_blur,
                blend,
                mask,
            } => {
                9u8.hash(h);
                opacity.to_bits().hash(h);
                backdrop_blur.is_some().hash(h);
                if let Some(blur) = backdrop_blur {
                    blur.radius.to_bits().hash(h);
                    let area = blur.area;
                    for v in [area.x, area.y, area.width, area.height] {
                        v.to_bits().hash(h);
                    }
                }
                blend.hash(h);
                mask.hash(h);
            }
            DrawCommand::PopLayer => 11u8.hash(h),
            DrawCommand::PushElement { element } => {
                12u8.hash(h);
                element.id.0.hash(h);
                element.semantics.hash(h);
                element.layout.hash(h);
            }
            DrawCommand::PopElement => 13u8.hash(h),
            DrawCommand::PushSurface { surface, links } => {
                14u8.hash(h);
                surface.hash(h);
                links.hash(h);
            }
            DrawCommand::PopSurface => 15u8.hash(h),
        }
    }
}

/// Feeds what the runs of a paragraph restyle into `h`.
pub fn hash_spans_into<H: Hasher>(spans: &[Span], h: &mut H) {
    for span in spans {
        span.range.hash(h);
        hash_declared(&span.over).hash(h);
        if let Some(fill) = span.fill {
            11u8.hash(h);
            [fill.r, fill.g, fill.b, fill.a].map(f32::to_bits).hash(h);
        }
        span.link.hash(h);
        span.ruby.hash(h);
        if let Some(held) = span.inline {
            12u8.hash(h);
            [held.width, held.height, held.baseline]
                .map(f32::to_bits)
                .hash(h);
            held.kept_with_word.hash(h);
        }
    }
}

fn hash_image_fill<H: Hasher>(fill: &crate::ImageFill, h: &mut H) {
    match fill {
        crate::ImageFill::Stretch => 0u8.hash(h),
        crate::ImageFill::Tile { scale } => {
            1u8.hash(h);
            scale.to_bits().hash(h);
        }
        crate::ImageFill::Slice(slice) => {
            2u8.hash(h);
            let insets = slice.insets;
            for value in [
                insets.top,
                insets.right,
                insets.bottom,
                insets.left,
                slice.scale,
            ] {
                value.to_bits().hash(h);
            }
        }
    }
}

/// The content hash of a command list.
pub fn hash_draw_commands(cmds: &[DrawCommand]) -> u64 {
    let mut h = FxHasher::default();
    hash_draw_commands_into(cmds, &mut h);
    h.finish()
}

/// The content hash of a plain-data slice, hashed as raw bytes.
pub fn hash_pod_slice<T: bytemuck::Pod>(data: &[T]) -> u64 {
    let bytes: &[u8] = bytemuck::cast_slice(data);
    let mut hasher = FxHasher::default();
    bytes.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
#[path = "hash.test.rs"]
mod tests;
