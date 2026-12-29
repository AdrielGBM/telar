//! [`SurfaceConventions`]: what the platform showing a surface says about it, which the tree on that surface lays out and takes input by.

use geometry_core::LayoutGrid;

use crate::{ConsumedKeys, FocusBoundary, KeyboardConvention};

/// How the platform a surface is shown on works, as far as the tree on it has to know. Reported by the platform, handed to each surface it shows before the tree on it is built, and carried to a guest drawn inside one with the surface it is given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceConventions {
    /// The smallest step the surface can resolve: [`LayoutGrid::UNIT`] for pixels, a cell for a terminal.
    pub grid: LayoutGrid,
    /// Whose keyboard the person at the surface has, which decides what `Mod` in a shortcut is and how a shortcut is shown.
    pub keyboard: KeyboardConvention,
    /// Whether a wheel notch glides to where it scrolls to rather than landing in one frame: off where the smallest visible step is a whole cell, since easing across one would repaint the same rows several times.
    pub smooth_wheel: bool,
    /// The chords what shows the surface keeps for itself whatever the tree answers: those a browser closes or changes a tab with, and those a terminal cannot tell from another key. A shortcut on one of them never runs.
    pub reserved_keys: ConsumedKeys,
    /// What Tab past the last focusable, or Shift+Tab past the first, does on the surface.
    pub focus_boundary: FocusBoundary,
    /// Whether what shows the surface reads each box as an element and lays it out by what it declares, rather than drawing the boxes where the tree put them.
    pub reads_elements: bool,
    /// Whether the surface moves the content of a scroll by itself and reports where it went, so the tree asks it for an offset rather than drawing the content displaced.
    pub scrolls_content: bool,
    /// Whether the surface selects text by itself, draws what is selected and reports it, rather than the tree doing so from the pointer.
    pub selects_text: bool,
}

impl SurfaceConventions {
    /// These for a surface shown as a document, which reads the elements, scrolls their content and selects their text by itself.
    pub const fn as_document(self) -> Self {
        Self {
            reads_elements: true,
            scrolls_content: true,
            selects_text: true,
            ..self
        }
    }

    /// These for a surface that is drawn, wherever it is drawn: all it shows, scrolls and selects is the tree's to do.
    pub const fn as_drawn(self) -> Self {
        Self {
            reads_elements: false,
            scrolls_content: false,
            selects_text: false,
            ..self
        }
    }
}

/// A drawn window of the system this was compiled for: pixels, its keyboard, a gliding wheel, no chord kept from the tree and a focus order that loops.
impl Default for SurfaceConventions {
    fn default() -> Self {
        Self {
            grid: LayoutGrid::UNIT,
            keyboard: KeyboardConvention::native(),
            smooth_wheel: true,
            reserved_keys: ConsumedKeys::EMPTY,
            focus_boundary: FocusBoundary::Wrap,
            reads_elements: false,
            scrolls_content: false,
            selects_text: false,
        }
    }
}
