//! The paint a box or path is drawn with: fill, border, corner radius and shadow.

use geometry_core::Rect;

use crate::{BorderRadius, Color};

use super::paint::{FillRule, Paint, Shadow, Stroke};

/// What a fillable shape shares. The outline is *not* here: a path is stroked, with a cap and a join that mean something along an open curve, and a box is framed, with a thickness per side that a path has no use for. They were one method while a rect carried a `Stroke` it only ever read two fields of.
pub trait ShapeStyle: Sized {
    /// The fill of the shape, for reading or replacing.
    fn fill_mut(&mut self) -> &mut Option<Paint>;
    /// The shadow of the shape, for reading or replacing.
    fn shadow_mut(&mut self) -> &mut Option<Shadow>;

    /// Fills the shape with `fill`.
    fn with_fill(mut self, fill: impl Into<Paint>) -> Self {
        *self.fill_mut() = Some(fill.into());
        self
    }
    /// Casts `shadow` behind the shape.
    fn with_shadow(mut self, shadow: Shadow) -> Self {
        *self.shadow_mut() = Some(shadow);
        self
    }
}

/// What a frame is for, which a document needs to tell a reader's forced colors: a frame follows their text color, and the ring that shows where the keyboard is follows their highlight. Every other target draws both alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BorderKind {
    /// A box's own frame.
    #[default]
    Frame,
    /// The ring that shows where the keyboard is: a control's focus ring, or the cursor a list draws on the item the arrows reached.
    FocusRing,
}

/// A box's frame: what it is painted with, and how thick it is on each side.
///
/// The thickness is defined here and nowhere else, and a rect has no `cap` or `join` to set: a [`Stroke`] carries those for a [`PathStyle`] and a line, where they matter.
///
/// Four numbers rather than one because a side of `0.0` is simply not there: a rule under a header, a divider down one edge. `Border::uniform` is the common case spelled once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    /// What the frame is painted with.
    pub paint: Paint,
    /// Thicknesses in `[top, right, bottom, left]` order.
    pub widths: [f32; 4],
    /// What the frame is for.
    pub kind: BorderKind,
}

impl Border {
    /// A frame of `paint` with the thicknesses `widths` in `[top, right, bottom, left]` order.
    pub fn new(paint: impl Into<Paint>, widths: [f32; 4]) -> Self {
        Self {
            paint: paint.into(),
            widths,
            kind: BorderKind::Frame,
        }
    }

    /// The same frame as the ring that shows where the keyboard is.
    pub fn as_focus_ring(self) -> Self {
        Self {
            kind: BorderKind::FocusRing,
            ..self
        }
    }

    /// The same thickness the whole way round.
    pub fn uniform(paint: impl Into<Paint>, width: f32) -> Self {
        Self::new(paint, [width; 4])
    }

    /// Different thicknesses on each side.
    pub fn per_side(paint: impl Into<Paint>, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self::new(paint, [top, right, bottom, left])
    }

    /// Whether this frame has any thickness — every side at zero draws nothing. A frame in a clear paint still has one, which a reader's forced colors repaint in their own; [`paints`](Self::paints) is whether it shows otherwise.
    pub fn is_visible(&self) -> bool {
        self.widths.iter().any(|w| *w > 0.0)
    }

    /// Whether this frame changes a pixel: it has a thickness, and a paint that is not clear.
    pub fn paints(&self) -> bool {
        self.is_visible() && !self.paint.is_clear()
    }
}

/// A frame a box declares in no color it shows: its thicknesses, what it is for and the corners it follows.
///
/// A reader's forced colors repaint every frame in their own, so a document draws this one too, as a line they can repaint, though nothing else draws it. See [`RectStyle::unpainted_frame`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnpaintedFrame {
    /// Thicknesses in `[top, right, bottom, left]` order.
    pub widths: [f32; 4],
    /// What the frame is for.
    pub kind: BorderKind,
    /// The corner rounding the frame follows.
    pub radius: BorderRadius,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
/// The paint a box is drawn with: fill, border, corner radius, shadow and opacity.
pub struct RectStyle {
    /// What the box is filled with, or `None` for no fill.
    pub fill: Option<Paint>,
    /// The frame around the box. See [`Border`].
    pub border: Option<Border>,
    /// The shadow cast behind the box, or `None` for none.
    pub shadow: Option<Shadow>,
    /// The rounding of each corner.
    pub radius: BorderRadius,
}

impl RectStyle {
    /// A solid `color` fill with every corner at `radius`.
    pub fn filled(color: Color, radius: f32) -> Self {
        Self {
            fill: Some(Paint::Solid(color)),
            radius: BorderRadius::all(radius),
            ..Self::default()
        }
    }

    /// Sets the rounding of each corner.
    pub fn with_radius(mut self, radius: BorderRadius) -> Self {
        self.radius = radius;
        self
    }

    /// Sets the frame around the box.
    pub fn with_border(mut self, border: Border) -> Self {
        self.border = Some(border);
        self
    }

    /// Whether this style changes a pixel: its fill, its frame or its shadow does. A corner radius alone shapes nothing that shows, so a box whose every part is absent or clear paints nothing.
    pub fn paints(&self) -> bool {
        self.fill.as_ref().is_some_and(|fill| !fill.is_clear())
            || self.border.as_ref().is_some_and(Border::paints)
            || self.shadow.as_ref().is_some_and(Shadow::paints)
    }

    /// The frame of a style that [paints nothing](Self::paints) but still has a thickness, on a box of `rect` with its corners fitted to it as a drawn box's are: no raster target draws it, and a document still declares it. `None` for a style that paints, whose frame travels with its paint, and for one with no frame.
    pub fn unpainted_frame(&self, rect: Rect) -> Option<UnpaintedFrame> {
        let border = self.border.filter(Border::is_visible)?;
        (!self.paints()).then_some(UnpaintedFrame {
            widths: border.widths,
            kind: border.kind,
            radius: self.radius.fitted(rect.width, rect.height),
        })
    }

    /// The border this style actually paints: its paint, and the four thicknesses in `[top, right, bottom, left]` order. `None` when there is nothing to draw.
    pub fn painted_border(&self) -> Option<(Paint, [f32; 4])> {
        let border = self.border?;
        border.is_visible().then_some((border.paint, border.widths))
    }
}

/// The inner edge of a border: the box pulled in by each side's thickness, with the corners tightened to match.
///
/// Shared rather than derived twice, because the rasterizer and the GPU have to agree to the pixel on where a border stops — one builds a path from it and the other an SDF, and a rule under a header that lands a half pixel apart between backends is a bug nobody can see until they switch machines.
///
/// `None` when the border leaves no interior at all: the box is thinner than its own frame, and the frame swallows it whole.
pub fn border_inner_shape(
    rect: Rect,
    radius: BorderRadius,
    widths: [f32; 4],
) -> Option<(Rect, BorderRadius)> {
    let [top, right, bottom, left] = widths;
    let width = rect.width - left - right;
    let height = rect.height - top - bottom;
    if !(width > 0.0 && height > 0.0) {
        return None;
    }
    let max_r = width.min(height) * 0.5;
    // A corner is pulled in by the thicker of the two sides meeting there. CSS uses an ellipse when they differ; `BorderRadius` holds one number per corner, and of the two the thicker side is the one that would otherwise cut across its own arc.
    let tighten = |r: f32, a: f32, b: f32| (r - a.max(b)).clamp(0.0, max_r);
    let inner_radius = BorderRadius {
        top_left: tighten(radius.top_left, top, left),
        top_right: tighten(radius.top_right, top, right),
        bottom_right: tighten(radius.bottom_right, bottom, right),
        bottom_left: tighten(radius.bottom_left, bottom, left),
    };
    Some((
        Rect::new(rect.x + left, rect.y + top, width, height),
        inner_radius,
    ))
}

impl ShapeStyle for RectStyle {
    fn fill_mut(&mut self) -> &mut Option<Paint> {
        &mut self.fill
    }
    fn shadow_mut(&mut self) -> &mut Option<Shadow> {
        &mut self.shadow
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
/// The paint a path is drawn with: fill, stroke, fill rule and shadow.
pub struct PathStyle {
    /// What the path is filled with, or `None` for no fill.
    pub fill: Option<Paint>,
    /// The outline of the path, or `None` for none.
    pub stroke: Option<Stroke>,
    /// The shadow cast behind the path, or `None` for none.
    pub shadow: Option<Shadow>,
    /// Which side of a self-intersecting path counts as inside the fill.
    pub fill_rule: FillRule,
}

impl PathStyle {
    /// Sets which side of a self-intersecting path is filled.
    pub fn with_fill_rule(mut self, rule: FillRule) -> Self {
        self.fill_rule = rule;
        self
    }

    /// Strokes the path. A cap and a join mean something along an open curve, which is why this is the path's own and not a box's frame.
    pub fn with_stroke(mut self, stroke: Stroke) -> Self {
        self.stroke = Some(stroke);
        self
    }
}

impl ShapeStyle for PathStyle {
    fn fill_mut(&mut self) -> &mut Option<Paint> {
        &mut self.fill
    }
    fn shadow_mut(&mut self) -> &mut Option<Shadow> {
        &mut self.shadow
    }
}

#[cfg(test)]
#[path = "shape.test.rs"]
mod tests;
