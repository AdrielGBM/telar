//! Passes run over a command list before it reaches a backend: fill-layer expansion, blur sizing and HiDPI scaling.

use std::sync::Arc;

use geometry_core::Transform;
use rustc_hash::FxHashMap;

use crate::style::Scale;
use crate::{
    BackdropBlur, Color, DrawCommand, Paint, PathData, PathStyle, RectStyle, Span, TextStyle,
};

fn fill_layer_alpha(style: &RectStyle) -> Option<f32> {
    // Skip when a shadow is present: shadow.color.a controls shadow opacity independently and would be incorrectly scaled inside a fill-alpha layer.
    if style.radius.is_zero() || style.shadow.is_some() {
        return None;
    }
    match style.fill {
        Some(Paint::Solid(c)) if c.a > 0.0 && c.a < 1.0 => Some(c.a),
        _ => None,
    }
}

fn would_expand_fill_layers(commands: &[DrawCommand]) -> bool {
    commands.iter().any(|cmd| match cmd {
        DrawCommand::Rect { style, .. } => fill_layer_alpha(style).is_some(),
        _ => false,
    })
}

/// Rewrites a translucent rounded fill as an opacity layer, so its anti-aliased corners composite once, and draws the box's border over that layer at the border's own alpha: the fill's alpha is the fill's alone, and a focus ring or frame on a soft wash stays as strong as on any other box. `None` when nothing needed expanding.
pub fn expand_fill_layers(commands: &[DrawCommand]) -> Option<Vec<DrawCommand>> {
    if !would_expand_fill_layers(commands) {
        return None;
    }
    let mut result = Vec::with_capacity(commands.len() + 4);
    for cmd in commands {
        if let DrawCommand::Rect { rect, style } = cmd
            && let Some(alpha) = fill_layer_alpha(style)
        {
            let mut opaque = RectStyle {
                border: None,
                ..**style
            };
            if let Some(Paint::Solid(c)) = opaque.fill {
                opaque.fill = Some(Paint::Solid(Color { a: 1.0, ..c }));
            }
            result.push(DrawCommand::PushLayer {
                opacity: alpha,
                backdrop_blur: None,
                blend: crate::BlendMode::Normal,
                mask: crate::LayerMask::None,
            });
            result.push(DrawCommand::Rect {
                rect: *rect,
                style: Arc::new(opaque),
            });
            result.push(DrawCommand::PopLayer);
            if style.painted_border().is_some() {
                result.push(DrawCommand::Rect {
                    rect: *rect,
                    style: Arc::new(RectStyle {
                        fill: None,
                        ..**style
                    }),
                });
            }
            continue;
        }
        result.push(cmd.clone());
    }
    Some(result)
}

/// The Gaussian deviation a CSS blur radius means.
pub fn blur_sigma(blur_radius: f32) -> f32 {
    blur_radius / 2.0
}

/// How many pixels of margin a blur of this sigma needs around its shape.
pub fn blur_padding(sigma: f32) -> i32 {
    (sigma * 3.0).ceil() as i32 + 1
}

fn scale_path_data(data: &crate::PathData, sf: f32) -> crate::PathData {
    let mut out = crate::PathData::new();
    for verb in data.verbs() {
        out = match verb {
            crate::PathVerb::MoveTo(p) => out.move_to(p.scale(sf)),
            crate::PathVerb::LineTo(p) => out.line_to(p.scale(sf)),
            crate::PathVerb::QuadTo { ctrl, to } => out.quad_to(ctrl.scale(sf), to.scale(sf)),
            crate::PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                out.cubic_to(ctrl1.scale(sf), ctrl2.scale(sf), to.scale(sf))
            }
            crate::PathVerb::Close => out.close(),
        };
    }
    out
}

fn scale_command(cmd: &DrawCommand, sf: f32) -> DrawCommand {
    match cmd {
        DrawCommand::Rect { rect, style } => DrawCommand::Rect {
            rect: rect.scale(sf),
            style: Arc::new((**style).scale(sf)),
        },
        DrawCommand::Text {
            text,
            spans,
            rect,
            style,
        } => DrawCommand::Text {
            text: text.clone(),
            spans: scaled_spans(spans, sf),
            rect: rect.scale(sf),
            style: Arc::new((**style).clone().scale(sf)),
        },
        DrawCommand::Image {
            data,
            rect,
            raster,
            fill,
        } => DrawCommand::Image {
            data: data.clone(),
            rect: rect.scale(sf),
            raster: *raster,
            fill: fill.scaled(sf),
        },
        DrawCommand::Line { p1, p2, style } => DrawCommand::Line {
            p1: p1.scale(sf),
            p2: p2.scale(sf),
            style: Arc::new((**style).scale(sf)),
        },
        DrawCommand::Path { data, style } => DrawCommand::Path {
            data: Arc::new(scale_path_data(data, sf)),
            style: Arc::new((**style).scale(sf)),
        },
        DrawCommand::PushClip { rect, radius } => DrawCommand::PushClip {
            rect: rect.scale(sf),
            radius: (*radius).scale(sf),
        },
        DrawCommand::PopClip => DrawCommand::PopClip,
        DrawCommand::PushMatrix { transform } => DrawCommand::PushMatrix {
            // Only the translation (e, f) is scaled; the linear part stays since sf*(a*x + c*y + e) = a*(sf*x) + c*(sf*y) + sf*e.
            transform: Transform {
                e: transform.e * sf,
                f: transform.f * sf,
                ..*transform
            },
        },
        DrawCommand::PopMatrix => DrawCommand::PopMatrix,
        DrawCommand::PushLayer {
            opacity,
            backdrop_blur,
            blend,
            mask,
        } => DrawCommand::PushLayer {
            opacity: *opacity,
            backdrop_blur: backdrop_blur.map(|blur| BackdropBlur {
                radius: blur.radius * sf,
                area: blur.area.scale(sf),
            }),
            blend: *blend,
            mask: *mask,
        },
        DrawCommand::PopLayer => DrawCommand::PopLayer,
        // Markers, not geometry: an element's box is described by the commands inside it, which scale.
        DrawCommand::PushElement { element } => DrawCommand::PushElement {
            element: element.clone(),
        },
        DrawCommand::PopElement => DrawCommand::PopElement,
        DrawCommand::PushSurface { surface, links } => DrawCommand::PushSurface {
            surface: *surface,
            links: *links,
        },
        DrawCommand::PopSurface => DrawCommand::PopSurface,
    }
}

/// Reusable scratch for scaling draw commands to physical pixels on the software path. Holds the output buffer plus per-frame caches keyed by the source `Arc` pointer, so a style shared by many commands (the common case for a UI tree) is scaled and heap-allocated once per frame rather than once per command.
#[derive(Default)]
pub struct ScaleScratch {
    storage: Vec<DrawCommand>,
    rect_styles: FxHashMap<usize, Arc<RectStyle>>,
    text_styles: FxHashMap<usize, Arc<TextStyle>>,
    path_styles: FxHashMap<usize, Arc<PathStyle>>,
    path_data: FxHashMap<usize, Arc<PathData>>,
}

impl ScaleScratch {
    /// An empty scratch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Scales every command in `commands` by `sf` into the reusable internal buffer and returns it. The pointer-keyed caches are cleared on entry, so a recycled allocator address can never yield a stale hit (ABA-safe); cache reuse only spans commands within this single call.
    pub fn scale_into(&mut self, commands: &[DrawCommand], sf: f32) -> &[DrawCommand] {
        self.forget();
        // Destructure so the output buffer and the caches are borrowed as disjoint fields in the loop.
        let Self {
            storage,
            rect_styles,
            text_styles,
            path_styles,
            path_data,
        } = self;
        storage.reserve(commands.len());
        for cmd in commands {
            storage.push(scale_command_cached(
                cmd,
                sf,
                rect_styles,
                text_styles,
                path_styles,
                path_data,
            ));
        }
        storage
    }

    /// Empties the buffer and every cache, letting go of the commands and styles they hold.
    pub fn forget(&mut self) {
        self.storage.clear();
        self.rect_styles.clear();
        self.text_styles.clear();
        self.path_styles.clear();
        self.path_data.clear();
    }
}

/// A paragraph's spans at the device scale. A span can set its own size and letter spacing, which are logical pixels like the paragraph's and have to follow the same factor, or a `<b>` at an explicit size would come out at the logical one on a HiDPI screen.
fn scaled_spans(spans: &Option<Arc<[Span]>>, sf: f32) -> Option<Arc<[Span]>> {
    let spans = spans.as_ref()?;
    Some(spans.iter().cloned().map(|s| s.scale(sf)).collect())
}

#[inline]
fn scaled_style_arc<T: Scale + Clone>(
    cache: &mut FxHashMap<usize, Arc<T>>,
    style: &Arc<T>,
    sf: f32,
) -> Arc<T> {
    let key = Arc::as_ptr(style) as usize;
    cache
        .entry(key)
        .or_insert_with(|| Arc::new((**style).clone().scale(sf)))
        .clone()
}

#[inline]
fn scaled_path_arc(
    cache: &mut FxHashMap<usize, Arc<PathData>>,
    data: &Arc<PathData>,
    sf: f32,
) -> Arc<PathData> {
    let key = Arc::as_ptr(data) as usize;
    cache
        .entry(key)
        .or_insert_with(|| Arc::new(scale_path_data(data, sf)))
        .clone()
}

fn scale_command_cached(
    cmd: &DrawCommand,
    sf: f32,
    rect_styles: &mut FxHashMap<usize, Arc<RectStyle>>,
    text_styles: &mut FxHashMap<usize, Arc<TextStyle>>,
    path_styles: &mut FxHashMap<usize, Arc<PathStyle>>,
    path_data: &mut FxHashMap<usize, Arc<PathData>>,
) -> DrawCommand {
    match cmd {
        DrawCommand::Rect { rect, style } => DrawCommand::Rect {
            rect: rect.scale(sf),
            style: scaled_style_arc(rect_styles, style, sf),
        },
        DrawCommand::Text {
            text,
            spans,
            rect,
            style,
        } => DrawCommand::Text {
            text: text.clone(),
            spans: scaled_spans(spans, sf),
            rect: rect.scale(sf),
            style: scaled_style_arc(text_styles, style, sf),
        },
        DrawCommand::Path { data, style } => DrawCommand::Path {
            data: scaled_path_arc(path_data, data, sf),
            style: scaled_style_arc(path_styles, style, sf),
        },
        // The remaining variants either allocate nothing per command (Line/clip/matrix/layer) or only bump an Arc refcount (Image), so the uncached path is already cheap.
        other => scale_command(other, sf),
    }
}

#[cfg(test)]
#[path = "preprocess.test.rs"]
mod tests;
