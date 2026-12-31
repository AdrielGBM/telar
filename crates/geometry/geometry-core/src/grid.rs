//! The step a surface can actually resolve.
//!
//! Every layout value in a Telar app is written in logical pixels, which assumes a surface that can put an edge anywhere. A terminal cannot: it has character cells, and an edge lands on a cell boundary or it lands on the wrong one. [`CellSize`](crate::CellSize) declares the exchange rate so layout runs unchanged, but an exchange rate alone leaves boxes whose height is a fraction of a cell — and a fractional box does not have a size, it has a *size that depends on where it is*.
//!
//! The arithmetic is why. A backend that quantizes maps an edge with `round(v / step)`, and rounds both edges of a box independently so two boxes sharing an edge share a cell instead of leaving a seam. The rows a box covers are then
//!
//! ```text
//! round((y + h) / step) - round(y / step)
//! ```
//!
//! which is a function of `y` as well as `h`. Only when `h` is a whole number of steps does it reduce to `h / step` for every `y` — so a box that is 2.3 cells tall is drawn 2 cells tall at one scroll offset and 3 at the next, and two identical boxes at different heights on the page disagree while nothing is moving at all.
//!
//! So each surface declares its grid and the layout pass honors it where sizes are *resolved*, not patched up where they are drawn. A surface that can put an edge anywhere leaves it at [`LayoutGrid::UNIT`], where every operation here is the identity and nothing downstream changes.

use std::fmt;

use crate::CellSize;

/// The smallest step a surface can resolve on each axis, in logical pixels: positive and finite on both, since every snap divides by it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutGrid {
    x: f32,
    y: f32,
}

/// A step that is not a positive, finite length on each axis, which a [`LayoutGrid`] and a [`CellSize`] both need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvalidStep {
    /// The step along x.
    pub x: f32,
    /// The step along y.
    pub y: f32,
}

impl fmt::Display for InvalidStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a step needs a positive, finite length on each axis, not {} by {}",
            self.x, self.y
        )
    }
}

impl std::error::Error for InvalidStep {}

pub(crate) const fn checked_step(x: f32, y: f32) -> Result<(f32, f32), InvalidStep> {
    if x.is_finite() && x > 0.0 && y.is_finite() && y > 0.0 {
        Ok((x, y))
    } else {
        Err(InvalidStep { x, y })
    }
}

impl Default for LayoutGrid {
    fn default() -> Self {
        Self::UNIT
    }
}

impl From<CellSize> for LayoutGrid {
    fn from(cell: CellSize) -> Self {
        Self {
            x: cell.width(),
            y: cell.height(),
        }
    }
}

impl LayoutGrid {
    /// A surface that can put an edge anywhere. Every snap is the identity.
    pub const UNIT: Self = Self { x: 1.0, y: 1.0 };

    /// A grid of `x` by `y` logical pixels, refusing a step that is not positive and finite.
    pub const fn new(x: f32, y: f32) -> Result<Self, InvalidStep> {
        match checked_step(x, y) {
            Ok((x, y)) => Ok(Self { x, y }),
            Err(error) => Err(error),
        }
    }

    /// The step along x in logical pixels.
    pub fn x(self) -> f32 {
        self.x
    }

    /// The step along y in logical pixels.
    pub fn y(self) -> f32 {
        self.y
    }

    /// Whether snapping can be skipped entirely.
    pub fn is_unit(self) -> bool {
        self.x == 1.0 && self.y == 1.0
    }

    /// A length that *is* an element — a width, a height. Rounds to the nearest step, except that anything strictly positive keeps at least one: quantization may not delete a box the author asked for.
    pub fn snap_size_x(self, v: f32) -> f32 {
        snap_size(v, self.x)
    }

    /// A size along y, snapped as [`snap_size_x`](Self::snap_size_x) snaps along x.
    pub fn snap_size_y(self, v: f32) -> f32 {
        snap_size(v, self.y)
    }

    /// A length that is *air* around elements — padding, a gap. Kept only if it nearly fills a step; otherwise it goes to zero. See `SPACE_KEPT_ABOVE`.
    pub fn snap_space_x(self, v: f32) -> f32 {
        snap_space(v, self.x)
    }

    /// A space along y, snapped as [`snap_space_x`](Self::snap_space_x) snaps along x.
    pub fn snap_space_y(self, v: f32) -> f32 {
        snap_space(v, self.y)
    }

    /// A position: where something sits, rather than how big it is. Rounds to the nearest step in both directions — a coordinate has no minimum to protect, and negatives (a scrolled-away origin) round the same way.
    pub fn snap_pos_x(self, v: f32) -> f32 {
        snap_to(v, self.x)
    }

    /// A position along y, snapped as [`snap_pos_x`](Self::snap_pos_x) snaps along x.
    pub fn snap_pos_y(self, v: f32) -> f32 {
        snap_to(v, self.y)
    }

    /// The step along x that what alignment leaves between two of them stands on: the nearest, and the first of two as near, so the odd step around something centered goes after it. The one rule for a line of text and for a box, which a surface of cells draws a whole cell apart where they round their own ways.
    pub fn aligned_x(self, v: f32) -> f32 {
        aligned(v, self.x)
    }

    /// The step along y that what alignment leaves between two of them stands on, as [`aligned_x`](Self::aligned_x) says along x.
    pub fn aligned_y(self, v: f32) -> f32 {
        aligned(v, self.y)
    }

    /// Where an edge of a laid-out box is drawn along x: on a whole step, as [`aligned_x`](Self::aligned_x) puts it, and on the unit grid on the nearest whole pixel. Layout puts a box where its lengths and its alignment take it, and a centered box lands between steps; an edge placed here is where the surface can draw it.
    pub fn edge_x(self, v: f32) -> f32 {
        edge(v, self.x)
    }

    /// Where an edge of a laid-out box is drawn along y, as [`edge_x`](Self::edge_x) says along x.
    pub fn edge_y(self, v: f32) -> f32 {
        edge(v, self.y)
    }
}

fn edge(v: f32, step: f32) -> f32 {
    match step == 1.0 {
        true => v.round(),
        false => aligned(v, step),
    }
}

/// How far past the middle of a step still counts as the middle, for the noise of the sums a position comes from.
const MIDDLE_NOISE: f32 = 1.0e-3;

fn aligned(v: f32, step: f32) -> f32 {
    if !v.is_finite() {
        return v;
    }
    (v / step - 0.5 - MIDDLE_NOISE).ceil() * step
}

/// Rounds half **up**, not half away from zero, and that is the whole of why this is not `f32::round`.
///
/// The invariant everything here rests on is that a whole number of steps stays a whole number of steps wherever it is put: `snap(y + h) - snap(y) == h` for `h` a multiple of `step`. That needs the rounding to commute with adding an integer, and half-away-from-zero does not — it changes direction at the origin, so `round(-2.5) = -3` while `round(53.5) = 54`, and a 56-cell box straddling zero comes out 57 cells tall. Which is precisely the case scrolling produces: a box pushed above the viewport has a negative `y`.
fn snap_to(v: f32, step: f32) -> f32 {
    if step == 1.0 || !v.is_finite() {
        return v;
    }
    (v / step + 0.5).floor() * step
}

fn snap_size(v: f32, step: f32) -> f32 {
    if step == 1.0 || !v.is_finite() || v <= 0.0 {
        return v;
    }
    snap_to(v, step).max(step)
}

/// How much of a step a piece of *space* has to fill before it is worth a whole one.
///
/// Not the midpoint, deliberately. Space is the one quantity where rounding up and rounding down are not symmetric mistakes: rounded down it leaves the layout tighter than it was drawn, while rounded up it spends the surface's scarcest axis — a terminal has tens of rows against hundreds of columns — on air the author asked half a row for. So air has to nearly fill a step to earn one.
///
/// Three quarters rather than some other bias because it is an exact fraction of the step, so the rule reads the same on both axes instead of landing between pixels on the narrower one: 12 of 16 keeps a row, 6 of 8 keeps a column, and 11 and 5 respectively collapse.
///
/// Sizes do not use it. A box is the thing itself rather than the space around it, so it rounds to the nearest step and never below one — quantization may not delete what the author asked for.
pub const SPACE_KEPT_ABOVE: f32 = 0.75;

fn snap_space(v: f32, step: f32) -> f32 {
    if step == 1.0 || !v.is_finite() || v <= 0.0 {
        return v;
    }
    let steps = v / step;
    let whole = steps.floor();
    if steps - whole >= SPACE_KEPT_ABOVE {
        (whole + 1.0) * step
    } else {
        whole * step
    }
}

#[cfg(test)]
#[path = "grid.test.rs"]
mod tests;
