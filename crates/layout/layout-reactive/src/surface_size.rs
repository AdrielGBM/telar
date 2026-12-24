//! How big each surface is, as reactive state: written by whatever hosts the tree when its surface is resized, read by the layout pass (for lengths written as a fraction of the surface) and by anything that chooses by size.
//!
//! Per surface, because every window, page and terminal has its own, and a component reads the one it was built on. One signal per side, so what follows only the width is not woken by a height that moves on its own — a phone's toolbar sliding away does exactly that.

use geometry_core::{Insets, Size};
use reactive_core::{RwSignal, batch, signal};

#[derive(Clone, Copy)]
struct Sides {
    width: RwSignal<f32>,
    height: RwSignal<f32>,
    safe_area: RwSignal<Insets>,
    maximized: RwSignal<bool>,
    scale_factor: RwSignal<f32>,
    /// The size the last layout pass resolved against, which moves only as that pass publishes its rects.
    laid_out: RwSignal<Size>,
}

reactive_core::surface_local! {
    /// The active surface's size, in the logical units its layout is written in.
    slot SIDES: Sides = Sides { width: signal(0.0), height: signal(0.0), safe_area: signal(Insets::default()), maximized: signal(false), scale_factor: signal(1.0), laid_out: signal(Size::new(0.0, 0.0)) };
    access with_sides, with_sides_ref;
    context SurfaceSizeContext;
}

// Copied out of the slot before any write: a write flushes effects, and one of them reading the size would re-enter the slot's borrow.
fn sides() -> Sides {
    with_sides_ref(|sides| *sides)
}

/// Records the active surface's new size, notifying only the sides that moved. The runner calls this before the tree hears the resize, so the layout pass that answers it already resolves against the new size.
pub fn set_surface_size(size: Size) {
    let sides = sides();
    batch(|| {
        if sides.width.peek() != size.width {
            sides.width.set(size.width);
        }
        if sides.height.peek() != size.height {
            sides.height.set(size.height);
        }
    });
}

/// Records `size` as the one the layout pass publishing now resolved against.
pub(crate) fn laid_out_at(size: Size) {
    let laid_out = sides().laid_out;
    if laid_out.peek() != size {
        laid_out.set(size);
    }
}

/// Reactive read of the active surface's size as the last layout pass resolved it: what the rects that pass published stand against. A box held against the surface's edges reads this rather than [`use_surface_size`], which moves on as the window is resized while the rects wait for the next pass. Zero before any pass.
pub fn use_laid_out_surface_size() -> Size {
    sides().laid_out.get()
}

/// Non-reactive read of the active surface's size, for the layout pass and event handlers.
pub fn peek_surface_size() -> Size {
    let sides = sides();
    Size::new(sides.width.peek(), sides.height.peek())
}

/// Reactive read of the active surface's size; subscribes the caller to both sides.
pub fn use_surface_size() -> Size {
    let sides = sides();
    Size::new(sides.width.get(), sides.height.get())
}

/// Reactive read of the active surface's width alone.
pub fn use_surface_width() -> f32 {
    sides().width.get()
}

/// Reactive read of the active surface's height alone.
pub fn use_surface_height() -> f32 {
    sides().height.get()
}

/// Records how far in from each edge the system keeps the active surface for itself. The runner calls it when the platform reports a change.
pub fn set_safe_area_insets(insets: Insets) {
    let safe_area = sides().safe_area;
    if safe_area.peek() != insets {
        safe_area.set(insets);
    }
}

/// Reactive read of how far in from each edge the system keeps the active surface for itself: bars, a notch, rounded corners. Zero where nothing is kept, which is a desktop window, a terminal and a headless surface.
pub fn use_safe_area_insets() -> Insets {
    sides().safe_area.get()
}

/// Records whether the window the active surface is drawn in is maximized. The runner calls it as the window is resized.
pub fn set_surface_maximized(maximized: bool) {
    let state = sides().maximized;
    if state.peek() != maximized {
        state.set(maximized);
    }
}

/// Reactive read of whether the window the active surface is drawn in is maximized, for a title bar drawn by the app to offer restoring it. `false` wherever there is no window to maximize.
pub fn use_surface_maximized() -> bool {
    sides().maximized.get()
}

/// Records how many device pixels one logical unit of the active surface covers. The runner calls it as the tree mounts and whenever the platform reports a new factor, and a frame drawing a canvas inside another surface keeps the canvas at the factor it is drawn at.
pub fn set_surface_scale_factor(factor: f32) {
    let state = sides().scale_factor;
    if state.peek() != factor {
        state.set(factor);
    }
}

/// Reactive read of how many device pixels one logical unit of the active surface covers, for what is rasterized ahead of drawing at the size it is drawn. 1 where nothing reported a factor.
pub fn use_surface_scale_factor() -> f32 {
    sides().scale_factor.get()
}

#[cfg(test)]
#[path = "surface_size.test.rs"]
mod tests;
