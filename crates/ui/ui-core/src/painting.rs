//! The box a paint, a transform or an outset closure is read for, so the `start` and `end` it names land on the sides of that box's own writing direction.
//!
//! The closures a box is drawn with take only its rect, and are written in many places; the box that runs them says which box it is around the call instead, and the logical helpers ask it here.

use std::cell::Cell;

use i18n_core::Direction;
use layout_core::NodeId;

reactive_core::dropless_thread_local! {
    static PAINTED: Cell<Option<NodeId>> = const { Cell::new(None) };
}

/// Runs `draw`, which draws the box `node` or measures an edge of it, as that box's, so a logical side or origin it resolves follows that box's direction.
pub(crate) fn painting<R>(node: NodeId, draw: impl FnOnce() -> R) -> R {
    struct Restore(Option<NodeId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PAINTED.with(|painted| painted.set(self.0));
        }
    }
    let _restore = Restore(PAINTED.with(|painted| painted.replace(Some(node))));
    draw()
}

/// The direction a `start` or `end` side or origin resolves in: the box being drawn's, as [`use_direction_at`](crate::use_direction_at) reads it, or the surface's where no box is.
pub(crate) fn painted_direction() -> Direction {
    PAINTED.with(Cell::get).map_or_else(
        crate::context::use_direction,
        crate::inherit::use_direction_at,
    )
}

#[cfg(test)]
#[path = "painting.test.rs"]
mod tests;
