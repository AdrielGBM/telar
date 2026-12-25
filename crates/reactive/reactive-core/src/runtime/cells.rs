//! The arena of the values owners keep and free, with nothing subscribed to them: what [`crate::OwnerCell`], [`crate::Kept`] and the handles made of them point into.

use std::any::Any;
use std::fmt;
use std::marker::PhantomData;
use std::panic::Location;
use std::rc::Rc;

use super::{CellId, MadeAt, RUNTIME};

/// A place in the arena, and where in the source it was made; `!Send`, because it names a place only in the creating thread's runtime.
#[derive(Clone, Copy)]
pub(crate) struct Slot {
    id: CellId,
    // In the handle and not the arena: what was there is gone when a read has to say where it was made.
    made_at: MadeAt,
    _ui_thread_only: PhantomData<*const ()>,
}

impl PartialEq for Slot {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Slot {}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.made_at.fmt(f)
    }
}

impl Slot {
    /// Hands `value` to the active owner: the scope's, or the surface's root outside every scope.
    #[cfg_attr(debug_assertions, track_caller)]
    pub(crate) fn new(value: Rc<dyn Any>) -> Self {
        let made_at = MadeAt::here();
        let id = RUNTIME.with(|rt| {
            let mut rt = rt.borrow_mut();
            let id = rt.cells.insert(value);
            super::owner::attach_cell(&mut rt, id);
            id
        });
        #[cfg(debug_assertions)]
        super::reruns::warn_of_a_handle_per_run(made_at);
        Self {
            id,
            made_at,
            _ui_thread_only: PhantomData,
        }
    }

    /// The value, held on its own so the runtime is free while it is used, or `None` once its owner is gone.
    pub(crate) fn get(self) -> Option<Rc<dyn Any>> {
        RUNTIME.with(|rt| rt.borrow().cells.get(self.id).map(Rc::clone))
    }

    /// Panics for a handle used once its owner is gone, `what` it is and how it was `used`; `instead` is what whoever outlives that owner has to hold.
    #[cold]
    #[track_caller]
    pub(crate) fn gone(self, what: fmt::Arguments<'_>, used: &str, instead: &str) -> ! {
        panic!(
            "{what} {used} after its owner was disposed.\n  \
             made at: {self}\n  \
             {used} at: {}\n\
             It goes with the owner it was made under: what may outlive that owner has to keep {instead}, not the \
             handle.",
            Location::caller()
        )
    }
}

pub(crate) fn is_tearing_down() -> bool {
    RUNTIME.with(|rt| rt.borrow().disposing > 0)
}

/// How many values owners keep for an [`crate::OwnerCell`], a [`crate::Kept`] or a handle made of one. See [`crate::live_signal_count`].
pub fn live_cell_count() -> usize {
    RUNTIME.with(|rt| rt.borrow().cells.len())
}
