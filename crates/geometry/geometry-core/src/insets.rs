/// The distance to each of a box's four physical edges, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Insets {
    /// The distance at the top edge.
    pub top: f32,
    /// The distance at the right edge.
    pub right: f32,
    /// The distance at the bottom edge.
    pub bottom: f32,
    /// The distance at the left edge.
    pub left: f32,
}

impl Insets {
    /// Insets of the given distance at each edge, in the order CSS lists them: top, right, bottom, left.
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// The same `inset` at every edge.
    pub const fn all(inset: f32) -> Self {
        Self::new(inset, inset, inset, inset)
    }
}
