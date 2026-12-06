//! A 2D point, and the arithmetic a transform needs on one.

/// A 2D point in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// The horizontal coordinate, growing rightward.
    pub x: f32,
    /// The vertical coordinate, growing downward.
    pub y: f32,
}

impl Point {
    /// A point at `(x, y)`.
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[cfg(test)]
#[path = "point.test.rs"]
mod tests;
