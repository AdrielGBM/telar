//! [`OwnerCell`]: a `Copy` handle on a value the active owner keeps.

use std::marker::PhantomData;
use std::panic::Location;
use std::rc::Rc;

use crate::runtime::{self, HeldAt, OpenBatch, SiteCell, Slot};

/// A value kept by the owner active when it was made and freed with it, read through a `Copy` handle that any number of closures can capture. Nothing subscribes to it: what a view shows and has to follow is a [`signal`](crate::signal).
///
/// Reading it after its owner is gone panics, naming where it was made and where it was read, so what may outlive its maker takes the value and not the handle. A handler, a callback or an effect that disposes the owner it runs under still has it until it returns. `!Send`, because the handle names a slot only in the creating thread's runtime.
///
/// ```
/// use telar_reactive_core::OwnerCell;
///
/// let visited = OwnerCell::new(Vec::new());
/// let visit = move |page: &'static str| visited.update(|pages| pages.push(page));
/// visit("home");
/// visit("settings");
/// assert_eq!(visited.with(Vec::len), 2);
/// ```
pub struct OwnerCell<T: 'static> {
    slot: Slot,
    _marker: PhantomData<T>,
}

// Hand-written, because `#[derive]` would bound these on `T`, which names what the cell holds and never what the handle stores.
impl<T: 'static> Clone for OwnerCell<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for OwnerCell<T> {}

/// Two handles are equal when they name the same cell, whatever it holds.
impl<T: 'static> PartialEq for OwnerCell<T> {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot
    }
}

impl<T: 'static> Eq for OwnerCell<T> {}

impl<T: 'static> OwnerCell<T> {
    /// Hands `value` to the active owner: the scope's, or the surface's root outside every scope.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn new(value: T) -> Self {
        Self {
            slot: Slot::new(Rc::new(SiteCell::new(value))),
            _marker: PhantomData,
        }
    }

    /// Lends the value to `f`, which may read anything and write any signal, and the effects those writes wake run after it returns; updating this cell inside it panics.
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let batch = OpenBatch::open();
        let result = self.read(f);
        batch.close();
        result
    }

    /// Changes the value in place, waking nothing; `f` may read anything and write any signal, whose effects run after it returns, but touching this cell inside it panics. Does nothing for a cell that a teardown in progress has already freed.
    #[track_caller]
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let Some(cell) = self.stored() else {
            if runtime::is_tearing_down() {
                return;
            }
            self.freed("updated");
        };
        let batch = OpenBatch::open();
        match cell.try_write() {
            Ok(mut value) => f(&mut value),
            Err(held) => self.lent("updated", &held),
        }
        batch.close();
    }

    fn stored(&self) -> Option<Rc<SiteCell<T>>> {
        let cell = self.slot.get()?;
        Some(cell.downcast().expect("cell type mismatch"))
    }

    #[track_caller]
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let Some(cell) = self.stored() else {
            self.freed("read");
        };
        match cell.try_read() {
            Ok(value) => f(&value),
            Err(held) => self.lent("read", &held),
        }
    }

    #[cold]
    #[track_caller]
    fn freed(&self, action: &str) -> ! {
        let type_name = std::any::type_name::<T>();
        self.slot.gone(
            format_args!("cell of type {type_name}"),
            action,
            "the value",
        )
    }

    #[cold]
    #[track_caller]
    fn lent(&self, action: &str, held: &HeldAt) -> ! {
        let type_name = std::any::type_name::<T>();
        panic!(
            "cell of type {type_name} {action} inside its own `.with` / `.update`.\n  \
             made at:    {}\n  \
             wanted by:  {}\n  \
             last taken: {held}\n\
             A cell cannot be updated while one of its own `.with` / `.update` closures is running, nor read while \
             its own `.update` is: copy what you need out of the closure and touch the cell after it returns.",
            self.slot,
            Location::caller()
        )
    }
}

impl<T: Clone + 'static> OwnerCell<T> {
    /// A clone of the value.
    #[track_caller]
    pub fn get(&self) -> T {
        self.read(T::clone)
    }
}

#[cfg(test)]
#[path = "owner_cell.test.rs"]
mod tests;
