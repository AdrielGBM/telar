//! [`Axis`]: which way something runs, across the line or down it.

use crate::Rect;

/// Which way something runs: a flex row or a column, a strip items are dragged along, a scroll's progress, and the axis a reader is told a slider, a splitter or a separator runs along. Not text direction (LTR/RTL), which answers a different question.
///
/// For a splitter the axis is that of the *bar itself*: a vertical bar sits between two panes side by side and is dragged left and right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    /// Along the x axis, left to right.
    Horizontal,
    /// Along the y axis, top to bottom.
    Vertical,
}

impl Axis {
    /// The coordinate of `point` along this axis.
    pub fn of(self, point: (f32, f32)) -> f32 {
        match self {
            Axis::Horizontal => point.0,
            Axis::Vertical => point.1,
        }
    }

    /// The center of `rect` along this axis.
    pub fn center(self, rect: &Rect) -> f32 {
        match self {
            Axis::Horizontal => rect.x + rect.width / 2.0,
            Axis::Vertical => rect.y + rect.height / 2.0,
        }
    }

    /// The axis across this one: what a rule dividing items laid out along this axis runs along.
    pub fn across(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    /// The word the axis is written as, in markup and to a document's reader: `horizontal` or `vertical`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}
