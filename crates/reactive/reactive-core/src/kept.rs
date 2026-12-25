//! [`Kept`]: what a `Copy` handle on something read and never changed is made of.

use std::any::Any;
use std::fmt;
use std::rc::Rc;

use crate::runtime::Slot;

/// What whoever may outlive the owner of a handle that has a `keep()` holds in its place, as [`Kept::open`] says it.
pub const KEEP_GIVES: &str = "what its `keep()` gives while the owner is alive";

/// A value the owner active when it was made keeps and frees, handed out as it is through a `Copy` handle: what the framework's own handles, a component's callback or its children, are made of.
///
/// `T` may be unsized, a `dyn Fn()`, so what is kept is one allocation and calling it one indirection. For a value of a component's own, or one that changes, take an [`OwnerCell`](crate::OwnerCell).
pub struct Kept<T: ?Sized + 'static> {
    slot: Slot,
    open: fn(Rc<dyn Any>) -> Rc<T>,
}

// Hand-written, because `#[derive]` would bound these on `T`, which names what is kept and never what the handle stores.
impl<T: ?Sized + 'static> Clone for Kept<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized + 'static> Copy for Kept<T> {}

impl<T: ?Sized + 'static> Kept<T> {
    /// Hands `value` to the active owner: the scope's, or the surface's root outside every scope. `open` takes it back out as a `T`, which a closure's own type is only known here to reach: `|held| held.downcast::<F>().unwrap()`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn new<V: 'static>(value: V, open: fn(Rc<dyn Any>) -> Rc<T>) -> Self {
        Self::shared(Rc::new(value), open)
    }

    /// [`new`](Self::new) for a value shared already, which the owner keeps a share of.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn shared<V: 'static>(value: Rc<V>, open: fn(Rc<dyn Any>) -> Rc<T>) -> Self {
        Self {
            slot: Slot::new(value),
            open,
        }
    }

    /// A share of the value, `None` once its owner is gone.
    pub fn get(self) -> Option<Rc<T>> {
        self.slot.get().map(self.open)
    }

    /// [`get`](Self::get) for a handle that names itself `what` as it is `used` once its owner is gone, which panics saying where it was made and used, and that what outlives the owner has to hold `instead`.
    #[track_caller]
    pub fn open(self, what: fmt::Arguments<'_>, used: &str, instead: &str) -> Rc<T> {
        match self.get() {
            Some(value) => value,
            None => self.slot.gone(what, used, instead),
        }
    }
}
