//! Gradient paint: the stops, and the linear and radial forms a backend resolves them into.

use geometry_core::{Point, Transform};

use crate::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
/// One stop: a color and its position along the ramp, in `0.0..=1.0`.
pub struct GradientStop {
    /// Where along the ramp the color is reached, from 0.0 at its start to 1.0 at its end.
    pub position: f32,
    /// The color at that position, straight (not premultiplied) alpha.
    pub color: Color,
}

impl GradientStop {
    /// A stop at `position` of color `color`.
    pub fn new(position: f32, color: Color) -> Self {
        Self { position, color }
    }
}

/// Up to [`GradientStops::CAPACITY`] gradient color stops. Fixed-size array preserves the `Copy` bound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStops {
    stops: [GradientStop; GradientStops::CAPACITY],
    count: u8,
}

impl GradientStops {
    /// The most stops a gradient holds.
    pub const CAPACITY: usize = 8;

    /// Stops from `(position, color)` pairs in the order given. More than [`CAPACITY`](Self::CAPACITY) is a caller error, which a debug build panics on and a release build answers by keeping the first ones.
    pub fn new(stops: &[(f32, Color)]) -> Self {
        debug_assert!(
            stops.len() <= Self::CAPACITY,
            "gradient has {} stops, max is {}",
            stops.len(),
            Self::CAPACITY
        );
        let count = stops.len().min(Self::CAPACITY) as u8;
        let mut arr = [GradientStop::new(0.0, Color::TRANSPARENT); Self::CAPACITY];
        for (i, &(position, color)) in stops.iter().take(Self::CAPACITY).enumerate() {
            arr[i] = GradientStop::new(position, color);
        }
        Self { stops: arr, count }
    }

    /// The stops in use, without the unused capacity.
    pub fn active(&self) -> &[GradientStop] {
        &self.stops[..self.count as usize]
    }

    /// Every stop at a fraction of the opacity it already had.
    pub fn faded(mut self, factor: f32) -> Self {
        for stop in &mut self.stops[..self.count as usize] {
            stop.color = stop.color.with_alpha(stop.color.a * factor);
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// Linear or radial, and the geometry each is defined by.
pub enum GradientKind {
    /// A ramp along the line from `start`, where the first stop lies, to `end`, where the last does.
    Linear {
        /// Where the ramp starts.
        start: Point,
        /// Where the ramp ends.
        end: Point,
    },
    /// `transform` carries the unit circle onto the ellipse the last stop lies on: its translation is the center and its linear part the radii, so whatever stretches or skews the drawing stretches the gradient with it.
    Radial {
        /// The transform that carries the unit circle onto the ellipse the last stop lies on.
        transform: Transform,
    },
}

impl GradientKind {
    /// The same geometry carried through `transform`.
    pub fn transformed(self, transform: Transform) -> Self {
        match self {
            GradientKind::Linear { start, end } => GradientKind::Linear {
                start: transform.apply(start),
                end: transform.apply(end),
            },
            GradientKind::Radial { transform: unit } => GradientKind::Radial {
                transform: unit.then(transform),
            },
        }
    }
}

const MIN_LINEAR_LENGTH_SQ: f32 = 0.0001;

#[derive(Debug, Clone, Copy, PartialEq)]
/// A gradient ready to paint: `ramp` takes a point's offset from `start` to its position along the stops, and `inverse` takes a point to the unit circle the radial's last stop lies on.
pub enum ResolvedGradient {
    /// One color, for a gradient with no extent to lay stops along.
    Solid(Color),
    /// A ramp along a line.
    Linear {
        /// Where the ramp starts.
        start: Point,
        /// Where the ramp ends.
        end: Point,
        /// What a point's offset from `start` is multiplied by to get its position along the stops.
        ramp: [f32; 2],
        /// The stops the ramp runs through.
        stops: GradientStops,
    },
    /// A ramp out from the center of an ellipse.
    Radial {
        /// The transform that carries the unit circle onto the ellipse the last stop lies on.
        transform: Transform,
        /// The inverse of `transform`, which takes a point to the unit circle.
        inverse: Transform,
        /// The stops the ramp runs through.
        stops: GradientStops,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// A gradient paint: its stops and the shape they are laid along.
pub struct Gradient {
    /// The shape the stops are laid along.
    pub kind: GradientKind,
    /// The color stops.
    pub stops: GradientStops,
}

impl Gradient {
    /// A linear gradient from `start`, where the first stop lies, to `end`, where the last does.
    pub fn linear(start: Point, end: Point, stops: &[(f32, Color)]) -> Self {
        Self {
            kind: GradientKind::Linear { start, end },
            stops: GradientStops::new(stops),
        }
    }

    /// A circular radial gradient, reaching its last stop `radius` from `center`.
    pub fn radial(center: Point, radius: f32, stops: &[(f32, Color)]) -> Self {
        let circle = Transform {
            a: radius,
            b: 0.0,
            c: 0.0,
            d: radius,
            e: center.x,
            f: center.y,
        };
        Self::elliptical(circle, stops)
    }

    /// A radial gradient over the ellipse `transform` carries the unit circle onto.
    pub fn elliptical(transform: Transform, stops: &[(f32, Color)]) -> Self {
        Self {
            kind: GradientKind::Radial { transform },
            stops: GradientStops::new(stops),
        }
    }

    /// What a backend paints: the gradient with its geometry made usable, or the one color it collapses to when it has no extent to lay stops along, which is its last stop as a gradient past its end paints.
    pub fn resolve(&self) -> ResolvedGradient {
        let stops = self.stops;
        let last = stops
            .active()
            .last()
            .map_or(Color::TRANSPARENT, |stop| stop.color);
        match self.kind {
            GradientKind::Linear { start, end } => {
                let (dx, dy) = (end.x - start.x, end.y - start.y);
                let len_sq = dx * dx + dy * dy;
                if len_sq > MIN_LINEAR_LENGTH_SQ {
                    ResolvedGradient::Linear {
                        start,
                        end,
                        ramp: [dx / len_sq, dy / len_sq],
                        stops,
                    }
                } else {
                    ResolvedGradient::Solid(last)
                }
            }
            GradientKind::Radial { transform } => match transform.invert() {
                Some(inverse) => ResolvedGradient::Radial {
                    transform,
                    inverse,
                    stops,
                },
                None => ResolvedGradient::Solid(last),
            },
        }
    }

    /// The same gradient with its geometry carried through `transform`.
    pub fn transformed(self, transform: Transform) -> Self {
        Self {
            kind: self.kind.transformed(transform),
            stops: self.stops,
        }
    }

    /// The color the gradient paints at `point`, in the space its geometry is in: what a target that cannot run the gradient per pixel draws a cell, a glyph or a corner in. Colors between stops blend straight, as every target's ramp does.
    pub fn color_at(&self, point: Point) -> Color {
        match self.resolve() {
            ResolvedGradient::Solid(color) => color,
            ResolvedGradient::Linear {
                start, ramp, stops, ..
            } => {
                let t = (point.x - start.x) * ramp[0] + (point.y - start.y) * ramp[1];
                stop_at(stops.active(), t.clamp(0.0, 1.0))
            }
            ResolvedGradient::Radial { inverse, stops, .. } => {
                let unit = inverse.apply(point);
                stop_at(stops.active(), unit.x.hypot(unit.y).clamp(0.0, 1.0))
            }
        }
    }
}

fn stop_at(stops: &[GradientStop], t: f32) -> Color {
    match stops {
        [] => Color::TRANSPARENT,
        [only] => only.color,
        _ => {
            if t <= stops[0].position {
                return stops[0].color;
            }
            for pair in stops.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if t <= b.position {
                    let span = b.position - a.position;
                    let k = if span <= f32::EPSILON {
                        0.0
                    } else {
                        (t - a.position) / span
                    };
                    return blend(a.color, b.color, k);
                }
            }
            stops[stops.len() - 1].color
        }
    }
}

fn blend(a: Color, b: Color, t: f32) -> Color {
    let m = |x: f32, y: f32| x + (y - x) * t;
    Color::rgba(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

#[cfg(test)]
#[path = "gradient.test.rs"]
mod tests;
