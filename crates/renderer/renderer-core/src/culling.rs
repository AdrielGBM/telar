//! What a command paints, in window space — the one answer both dirty tracking and layer sizing ask for.

use geometry_core::{Rect, Transform};

use crate::transform_clip_rect;
use crate::{
    BorderRadius, DecorationStyle, DrawCommand, LineCap, LineJoin, MITER_LIMIT, PathData,
    PathStyle, Shadow, Span, Stroke, TextStyle, WAVY_UNDERLINE_DEPTH,
};

/// Font ascender/line-height metrics expressed as ratios relative to `font_size`. Default values are conservative approximations that hold for most common fonts.
#[derive(Clone, Copy)]
pub struct FontMetrics {
    /// Multiplier for line height: `font_size * line_height_factor` gives the full line height.
    pub line_height_factor: f32,
    /// Fraction of `font_size` by which glyphs can extend above the rect's top edge (ascender overshoot).
    pub ascender_ratio: f32,
}

impl Default for FontMetrics {
    fn default() -> Self {
        Self {
            line_height_factor: 1.2,
            ascender_ratio: 0.25,
        }
    }
}

/// Whether a rect intersects `clip`. A `None` clip clips nothing, so everything overlaps it.
pub fn overlaps(x: f32, y: f32, w: f32, h: f32, clip: Option<Rect>) -> bool {
    match clip {
        None => true,
        Some(c) => Rect::new(x, y, w, h).overlaps(c),
    }
}

/// Grows a rect by the room a shadow needs around it, offset included.
pub fn expand_for_shadow(
    rect: Rect,
    blur_radius: f32,
    spread: f32,
    offset_x: f32,
    offset_y: f32,
) -> Rect {
    // Through the renderers' own padding: a smaller expansion here leaves stale shadow pixels outside the dirty rect when a shadow moves.
    let expand =
        crate::preprocess::blur_padding(crate::preprocess::blur_sigma(blur_radius)) as f32 + spread;
    let expanded = Rect::new(
        rect.x - expand,
        rect.y - expand,
        rect.width + expand * 2.0,
        rect.height + expand * 2.0,
    );
    let shifted = Rect::new(
        expanded.x + offset_x,
        expanded.y + offset_y,
        expanded.width,
        expanded.height,
    );
    rect.union(shifted)
}

/// `line` grown by how far `stroke` reaches past it: half its width, and at a sharp corner or a squared end as far as that sticks out. `turns` says whether the line has corners.
fn stroked(line: Rect, stroke: &Stroke, turns: bool) -> Rect {
    let corner = match stroke.join {
        LineJoin::Miter if turns => MITER_LIMIT,
        _ => 1.0,
    };
    let end = match stroke.cap {
        LineCap::Square => std::f32::consts::SQRT_2,
        LineCap::Butt | LineCap::Round => 1.0,
    };
    outset(line, stroke.width / 2.0 * corner.max(end))
}

fn outset(rect: Rect, by: f32) -> Rect {
    Rect::new(
        rect.x - by,
        rect.y - by,
        rect.width + by * 2.0,
        rect.height + by * 2.0,
    )
}

/// `painted`, where a line `stroke` wide was painted under `matrix`: one no wider than a pixel is drawn over the two it falls between, so it reaches past its own width into either.
fn straddled(painted: Rect, stroke: &Stroke, matrix: Transform) -> Rect {
    match stroke.width * matrix.scale() <= 1.0 {
        true => outset(painted, 1.0),
        false => painted,
    }
}

/// `rect` out to whole pixels, which is how what is drawn ahead of time, the glyphs of a text or a blurred shadow, is laid down before any transform.
pub(crate) fn whole_pixels(rect: Rect) -> Rect {
    let (x, y) = (rect.x.floor(), rect.y.floor());
    Rect::new(
        x,
        y,
        rect.x.ceil() + rect.width.ceil() - x,
        rect.y.ceil() + rect.height.ceil() - y,
    )
}

/// What a command paints, in window space, or `None` for one that paints nothing.
pub fn command_visual_rect(
    cmd: &DrawCommand,
    matrix: Transform,
    font_metrics: &FontMetrics,
) -> Option<Rect> {
    let shadowed = |rect: Rect, shadow: Option<Shadow>| match shadow {
        Some(s) => whole_pixels(expand_for_shadow(
            rect,
            s.blur_radius,
            s.spread,
            s.offset_x,
            s.offset_y,
        )),
        None => rect,
    };
    match cmd {
        DrawCommand::Rect { rect, style } => {
            Some(transform_clip_rect(matrix, shadowed(*rect, style.shadow)))
        }
        DrawCommand::Text {
            rect, style, spans, ..
        } => {
            let ascender_overshoot = style.font_size * font_metrics.ascender_ratio;
            let extra_bottom =
                last_line_overshoot(rect.height, style, spans.as_deref(), font_metrics)
                    + underline_overshoot(style, spans.as_deref());
            let inked = whole_pixels(Rect::new(
                rect.x,
                rect.y - ascender_overshoot,
                rect.width,
                rect.height + ascender_overshoot + extra_bottom,
            ));
            let shadow = style.text_shadow.cast();
            Some(transform_clip_rect(matrix, shadowed(inked, shadow)))
        }
        DrawCommand::Image { rect, .. } => Some(transform_clip_rect(matrix, *rect)),
        DrawCommand::Line { p1, p2, style } => {
            let ends = Rect::new(
                p1.x.min(p2.x),
                p1.y.min(p2.y),
                (p2.x - p1.x).abs(),
                (p2.y - p1.y).abs(),
            );
            let painted = transform_clip_rect(matrix, stroked(ends, style, false));
            Some(straddled(painted, style, matrix))
        }
        DrawCommand::Path { data, style } => {
            let outline = path_outline(data, style)?;
            let painted = transform_clip_rect(matrix, shadowed(outline, style.shadow));
            Some(match &style.stroke {
                Some(stroke) => straddled(painted, stroke, matrix),
                None => painted,
            })
        }
        DrawCommand::PushClip { .. }
        | DrawCommand::PopClip
        | DrawCommand::PushMatrix { .. }
        | DrawCommand::PopMatrix
        | DrawCommand::PushLayer { .. }
        | DrawCommand::PopLayer
        | DrawCommand::PushElement { .. }
        | DrawCommand::PopElement
        | DrawCommand::PushSurface { .. }
        | DrawCommand::PopSurface => None,
    }
}

/// What a path fills and strokes, without its shadow, before any transform.
pub fn path_outline(data: &PathData, style: &PathStyle) -> Option<Rect> {
    let base = data.bounds()?;
    Some(match &style.stroke {
        Some(stroke) => stroked(base, stroke, data.turns()),
        None => base,
    })
}

/// Unions `new_rect` into `current`, starting the accumulation when it is `None`.
pub fn extend_bounds(current: Option<Rect>, new_rect: Rect) -> Option<Rect> {
    Some(current.map_or(new_rect, |b| b.union(new_rect)))
}

/// Scopes stack innermost last; closing one does not fold its bounds into its parent — that is the caller's to [`include`](Self::include).
pub struct PaintBounds<T> {
    open: Vec<(T, Option<Rect>)>,
}

impl<T> PaintBounds<T> {
    /// An empty stack with no scope open.
    pub fn new() -> Self {
        Self { open: Vec::new() }
    }

    /// Opens `scope` as the innermost scope, with nothing painted in it yet.
    pub fn open(&mut self, scope: T) {
        self.open.push((scope, None));
    }

    /// Unions `rect` into the innermost scope's bounds; does nothing when no scope is open.
    pub fn include(&mut self, rect: Rect) {
        if let Some((_, bounds)) = self.open.last_mut() {
            *bounds = extend_bounds(*bounds, rect);
        }
    }

    /// The innermost open scope, if any.
    pub fn innermost(&mut self) -> Option<&mut T> {
        self.open.last_mut().map(|(scope, _)| scope)
    }

    /// Closes the innermost scope and returns it with the bounds painted in it, `None` when nothing was.
    pub fn close(&mut self) -> Option<(T, Option<Rect>)> {
        self.open.pop()
    }

    /// The open scopes, outermost first.
    pub fn scopes(&self) -> impl Iterator<Item = &T> {
        self.open.iter().map(|(scope, _)| scope)
    }

    /// How many scopes are open.
    pub fn depth(&self) -> usize {
        self.open.len()
    }

    /// Drops every open scope.
    pub fn clear(&mut self) {
        self.open.clear();
    }
}

impl<T> Default for PaintBounds<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// The square each corner of `rect` curves inside, clockwise from the top left, its radius held to half of either side as whatever draws the corner holds it.
pub fn corner_boxes(rect: Rect, radius: BorderRadius) -> [Rect; 4] {
    let (w, h) = (rect.width, rect.height);
    let side = |r: f32| r.min(w / 2.0).min(h / 2.0).max(0.0);
    let (tl, tr, br, bl) = (
        side(radius.top_left),
        side(radius.top_right),
        side(radius.bottom_right),
        side(radius.bottom_left),
    );
    [
        Rect::new(rect.x, rect.y, tl, tl),
        Rect::new(rect.x + w - tr, rect.y, tr, tr),
        Rect::new(rect.x + w - br, rect.y + h - br, br, br),
        Rect::new(rect.x, rect.y + h - bl, bl, bl),
    ]
}

/// How far past the bottom of a box `height` tall the last line of a text may reach: a line that starts inside the box is drawn whole, and one that starts below it is not drawn.
fn last_line_overshoot(
    height: f32,
    style: &TextStyle,
    spans: Option<&[Span]>,
    font_metrics: &FontMetrics,
) -> f32 {
    let natural = font_metrics.line_height_factor;
    let line = |style: &TextStyle| {
        style.font_size
            * style
                .line_height
                .factor()
                .map_or(natural, |own| own.max(natural))
    };
    let Some(spans) = spans else {
        let line = line(style);
        // A box as tall as its lines comes a rounding error away from a whole number of them.
        let lines = (height / line.max(f32::MIN_POSITIVE) - 0.01)
            .ceil()
            .max(1.0);
        return (lines * line - height).max(0.0);
    };
    let sizes = spans
        .iter()
        .map(|span| line(&span.over.over(style, geometry_core::Size::ZERO)));
    sizes.fold(line(style), f32::max)
}

/// How far below the text's own box an underline may reach: as far as its offset and thickness would take it were the last baseline on the box's bottom edge, a bound the real line never exceeds.
fn underline_overshoot(style: &TextStyle, spans: Option<&[Span]>) -> f32 {
    let reach = |style: &TextStyle| {
        let decoration = style.decoration;
        if !decoration.is_drawn() {
            return 0.0;
        }
        let from_font = style.font_size * UNDERLINE_FROM_FONT_RATIO;
        let thickness = decoration.thickness.or_font(from_font);
        let swing = match decoration.style {
            DecorationStyle::Solid => 0.0,
            DecorationStyle::Wavy => thickness * WAVY_UNDERLINE_DEPTH,
        };
        (decoration.offset.or_font(from_font) + thickness + swing).max(0.0)
    };
    spans
        .unwrap_or_default()
        .iter()
        .map(|span| reach(&span.over.over(style, geometry_core::Size::ZERO)))
        .fold(reach(style), f32::max)
}

/// A bound on a face's own underline offset and thickness, each as a fraction of the size: faces put both well under a tenth of the em.
const UNDERLINE_FROM_FONT_RATIO: f32 = 0.15;

#[cfg(test)]
#[path = "culling.test.rs"]
mod tests;
