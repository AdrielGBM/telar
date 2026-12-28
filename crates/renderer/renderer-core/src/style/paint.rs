//! [`Paint`]: a solid color or a gradient, and what every fill and stroke resolves to.

use crate::Color;

use super::dash::Dash;
use super::gradient::Gradient;

#[derive(Debug, Clone, Copy, PartialEq)]
/// What a fill or stroke is drawn with: a solid color or a gradient.
pub enum Paint {
    /// One color.
    Solid(Color),
    /// A gradient of colors.
    Gradient(Gradient),
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

impl Paint {
    /// The color of a solid paint, or the first stop of a gradient, or transparent when it has none.
    pub fn solid_color(&self) -> Color {
        match self {
            Paint::Solid(c) => *c,
            Paint::Gradient(g) => g
                .stops
                .active()
                .first()
                .map_or(Color::TRANSPARENT, |s| s.color),
        }
    }

    /// Whether this paint leaves everything it covers as it was: a color with no alpha, or a gradient whose every stop has none.
    pub fn is_clear(&self) -> bool {
        match self {
            Paint::Solid(color) => color.a <= 0.0,
            Paint::Gradient(gradient) => gradient
                .stops
                .active()
                .iter()
                .all(|stop| stop.color.a <= 0.0),
        }
    }

    /// The same paint at a fraction of the opacity it already had.
    ///
    /// Scales the alpha rather than setting one, so quieting something already quiet makes it quieter rather than louder — which is what a caller means when the paint is one it was handed rather than one it chose.
    pub fn faded(self, factor: f32) -> Self {
        match self {
            Paint::Solid(c) => Paint::Solid(c.with_alpha(c.a * factor)),
            Paint::Gradient(g) => Paint::Gradient(Gradient {
                stops: g.stops.faded(factor),
                ..g
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
/// How a stroke ends.
pub enum LineCap {
    /// The stroke stops flat at the end point.
    #[default]
    Butt,
    /// The stroke ends in a half circle centered on the end point.
    Round,
    /// The stroke extends half its width past the end point, squared off.
    Square,
}

/// How many times its width a stroke's sharp corner may reach before it is cut off flat, as [`LineJoin::Miter`] draws it.
pub const MITER_LIMIT: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
/// How two stroke segments meet.
pub enum LineJoin {
    /// The outer edges extend until they meet in a point.
    #[default]
    Miter,
    /// The corner is rounded.
    Round,
    /// The corner is cut off flat.
    Bevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
/// Which side of a self-intersecting path counts as inside.
pub enum FillRule {
    /// Inside where the path winds around the point a non-zero number of times.
    #[default]
    Winding,
    /// Inside where a ray from the point crosses the path an odd number of times.
    EvenOdd,
}

/// Stroke style for drawing primitives. Includes `join` to control how corners are rendered in paths and rects; for line segments `join` is unused and defaults to `Miter`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    /// What the stroke is drawn with.
    pub paint: Paint,
    /// The thickness in logical pixels, centered on the path.
    pub width: f32,
    /// How each end of the stroke is drawn.
    pub cap: LineCap,
    /// How segments of the stroke meet.
    pub join: LineJoin,
    /// The pattern the stroke is drawn in, or `None` for a solid one. See [`Dash`].
    pub dash: Option<Dash>,
}

impl Stroke {
    /// A solid stroke of `paint` and `width`, with the default cap and join.
    pub fn new(paint: impl Into<Paint>, width: f32) -> Self {
        Self {
            paint: paint.into(),
            width,
            cap: LineCap::default(),
            join: LineJoin::default(),
            dash: None,
        }
    }

    /// Draws the stroke in dashes: `pattern` alternates drawn and skipped lengths, starting with a drawn one, and `offset` is how far into it the stroke starts. `with_dash(&[1.0, 4.0], 0.0)` is a dotted line. A pattern that draws no dashes leaves the stroke solid; see [`Dash::new`].
    pub fn with_dash(mut self, pattern: &[f32], offset: f32) -> Self {
        self.dash = Dash::new(pattern, offset);
        self
    }

    /// Sets how each end of the stroke is drawn.
    pub fn with_cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    /// Sets how segments of the stroke meet.
    pub fn with_join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// A drop shadow: its color, offset, blur and spread.
pub struct Shadow {
    /// How far the shadow is shifted right of the shape, in logical pixels.
    pub offset_x: f32,
    /// How far the shadow is shifted below the shape, in logical pixels.
    pub offset_y: f32,
    /// How far the shadow's edge is blurred, in logical pixels; zero is a hard edge.
    pub blur_radius: f32,
    /// How far the shadow grows past the shape on every side before it is blurred, in logical pixels.
    pub spread: f32,
    /// The shadow's color.
    pub color: Color,
}

impl Shadow {
    /// A shadow shifted by `offset_x` and `offset_y` and blurred by `blur_radius`, all in logical pixels, with no spread.
    pub fn new(offset_x: f32, offset_y: f32, blur_radius: f32, color: Color) -> Self {
        Self {
            offset_x,
            offset_y,
            blur_radius,
            spread: 0.0,
            color,
        }
    }

    /// Sets how far the shadow grows past the shape on every side.
    pub fn with_spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }

    /// Whether this shadow darkens anything: one cast in a color with no alpha does not.
    pub fn paints(&self) -> bool {
        self.color.a > 0.0
    }
}

#[cfg(test)]
#[path = "paint.test.rs"]
mod tests;
