//! Logical rects to cell rects, and what color a paint is at a point.

use geometry_core::{CellSize, Point, Rect, Transform};
use renderer_core::{Color, Gradient, GradientStop, Paint, ResolvedGradient};

/// A half-open rectangle of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRect {
    /// The first column included.
    pub col0: i32,
    /// The first row included.
    pub row0: i32,
    /// The first column past the rect.
    pub col1: i32,
    /// The first row past the rect.
    pub row1: i32,
}

impl CellRect {
    /// The rect that holds no cells.
    pub const EMPTY: Self = Self {
        col0: 0,
        row0: 0,
        col1: 0,
        row1: 0,
    };

    /// The cells a logical rect covers. Both edges are rounded independently, never the width — that is what makes two boxes sharing an edge share a column instead of leaving a seam or overlapping by one.
    pub fn of(rect: Rect, cell: CellSize) -> Self {
        Self {
            col0: cell.col_at(rect.x),
            row0: cell.row_at(rect.y),
            col1: cell.col_at(rect.x + rect.width),
            row1: cell.row_at(rect.y + rect.height),
        }
    }

    /// The cells in both rects, or [`EMPTY`](Self::EMPTY) when they share none.
    pub fn intersect(self, other: Self) -> Self {
        let r = Self {
            col0: self.col0.max(other.col0),
            row0: self.row0.max(other.row0),
            col1: self.col1.min(other.col1),
            row1: self.row1.min(other.row1),
        };
        if r.is_empty() { Self::EMPTY } else { r }
    }

    /// Whether the rect holds no cells.
    pub fn is_empty(self) -> bool {
        self.col1 <= self.col0 || self.row1 <= self.row0
    }

    /// The width in cells, zero for an empty rect.
    pub fn cols(self) -> u16 {
        (self.col1 - self.col0).max(0) as u16
    }

    /// The height in cells, zero for an empty rect.
    pub fn rows(self) -> u16 {
        (self.row1 - self.row0).max(0) as u16
    }
}

/// The color a paint takes at a point, in the same space the point is given in.
///
/// A gradient's stops live in the space its command was emitted in, so the caller hands over a paint whose geometry has already been mapped through the active matrix — which is exact for any affine transform, and the reason this takes a mapped `Paint` rather than a matrix of its own.
pub fn sample(paint: &Paint, x: f32, y: f32) -> Color {
    match paint {
        Paint::Solid(c) => *c,
        Paint::Gradient(g) => sample_gradient(g, x, y),
    }
}

fn sample_gradient(g: &Gradient, x: f32, y: f32) -> Color {
    match g.resolve() {
        ResolvedGradient::Solid(color) => color,
        ResolvedGradient::Linear {
            start, ramp, stops, ..
        } => {
            let t = (x - start.x) * ramp[0] + (y - start.y) * ramp[1];
            stop_at(stops.active(), t.clamp(0.0, 1.0))
        }
        ResolvedGradient::Radial { inverse, stops, .. } => {
            let unit = inverse.apply(Point::new(x, y));
            stop_at(stops.active(), unit.x.hypot(unit.y).clamp(0.0, 1.0))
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
                    return lerp(a.color, b.color, k);
                }
            }
            stops[stops.len() - 1].color
        }
    }
}

fn lerp(a: Color, b: Color, t: f32) -> Color {
    let m = |x: f32, y: f32| x + (y - x) * t;
    Color::rgba(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

/// The same paint with its geometry mapped through `matrix`, so it can be sampled in window space.
pub fn mapped(paint: &Paint, matrix: Transform) -> Paint {
    match paint {
        Paint::Gradient(g) => Paint::Gradient(g.transformed(matrix)),
        solid => *solid,
    }
}

/// The center of a cell, in logical units — where a paint is sampled for it.
pub fn cell_center(col: i32, row: i32, cell: CellSize) -> Point {
    Point::new(
        (col as f32 + 0.5) * cell.width(),
        (row as f32 + 0.5) * cell.height(),
    )
}

#[cfg(test)]
#[path = "geom.test.rs"]
mod tests;
