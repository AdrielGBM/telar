//! Where a dragged item lands in a strip of items, and how to put it there.
//!
//! The whole of drag-to-reorder that is not the caller's: given the laid-out rects of the items in display order and where the pointer is, which slot is this, and what does the list look like once the item goes there. Everything above it — which strip, what a chip looks like, whether a drop may cross into another window — stays with the widget that owns those questions.
//!
//! The two rules here are the two that get written differently every time. A slot is decided by an item's **center**, not by its edges, so passing the midpoint of a neighbor is what moves the gap rather than reaching its far edge. And a target slot counts positions in the list *before* the move, so moving an item rightwards has to account for the hole it leaves behind — the off-by-one that makes "drag one to the end" land one short.

use std::ops::Range;

use geometry_core::Rect;
use i18n_core::Direction;
use layout_core::Axis;

/// The slot a pointer at `point` names, given the items' laid-out `rects` in display order: the number of items whose center it has passed.
///
/// The result indexes the list *as displayed*, so it ranges over `0..=rects.len()` — `len()` meaning "past the last item". Feed it to [`apply_move`], which is what knows that a slot counted before the move is not the index the item ends up at.
///
/// `rects` must be in display order; a strip that lays out its items in a different order than it stores them has to permute before calling, since nothing here can tell the two apart. A row read in `direction` right to left runs from its right end, so there the pointer passes a center by going left of it.
pub fn insertion_index(
    rects: &[Rect],
    point: (f32, f32),
    axis: Axis,
    direction: Direction,
) -> usize {
    let run = Run { axis, direction };
    let along = run.along(point);
    rects
        .iter()
        .filter(|rect| {
            let (start, length) = run.span(rect);
            start + length / 2.0 < along
        })
        .count()
        .min(rects.len())
}

/// Which way the items of a strip run: along `axis`, read in `direction`, which turns a row read right to left around.
#[derive(Clone, Copy)]
pub(crate) struct Run {
    pub(crate) axis: Axis,
    pub(crate) direction: Direction,
}

impl Run {
    fn reversed(self) -> bool {
        self.axis == Axis::Horizontal && self.direction == Direction::Rtl
    }

    /// How far along the strip `point` is, growing in the order its items are read.
    pub(crate) fn along(self, point: (f32, f32)) -> f32 {
        match self.reversed() {
            true => -point.0,
            false => self.axis.of(point),
        }
    }

    /// Where `rect` starts along the strip and how long it is, in the order its items are read.
    pub(crate) fn span(self, rect: &Rect) -> (f32, f32) {
        match (self.axis, self.reversed()) {
            (Axis::Horizontal, true) => (-(rect.x + rect.width), rect.width),
            (Axis::Horizontal, false) => (rect.x, rect.width),
            (Axis::Vertical, _) => (rect.y, rect.height),
        }
    }
}

/// The runs of `rects`, in display order, that each stand on one line along `axis`: the whole of them in a strip, and one run per line where they wrap onto further lines across it.
///
/// A line ends where the next rect starts at or past the far edge, across the axis, of every rect on it so far.
pub fn item_lines(rects: &[Rect], axis: Axis) -> Vec<Range<usize>> {
    let across = |rect: &Rect| match axis {
        Axis::Horizontal => (rect.y, rect.y + rect.height),
        Axis::Vertical => (rect.x, rect.x + rect.width),
    };
    let mut lines = Vec::new();
    let mut first = 0;
    let (mut line_from, mut line_to) = (f32::INFINITY, f32::NEG_INFINITY);
    for (index, rect) in rects.iter().enumerate() {
        let (from, to) = across(rect);
        if index > first && line_to > line_from && from >= line_to {
            lines.push(first..index);
            first = index;
            (line_from, line_to) = (f32::INFINITY, f32::NEG_INFINITY);
        }
        line_from = line_from.min(from);
        line_to = line_to.max(to);
    }
    lines.push(first..rects.len());
    lines
}

/// Moves the item at `from` into slot `to`, where `to` counts positions in `items` **as it is now** — the frame of reference [`insertion_index`] answers in. Returns whether anything moved.
///
/// Dropping an item onto the slot it already occupies (or the one immediately after it, which is the same place once the item is lifted out) is not a move, and reports as such so a caller can skip writing a signal nothing changed.
pub fn apply_move<T>(items: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= items.len() {
        return false;
    }
    let to = to.min(items.len());
    // Removing `from` first shifts every later position down one, so a slot past it is one too far.
    let target = if to > from { to - 1 } else { to };
    if target == from {
        return false;
    }
    let item = items.remove(from);
    items.insert(target, item);
    true
}

#[cfg(test)]
#[path = "reorder.test.rs"]
mod tests;
