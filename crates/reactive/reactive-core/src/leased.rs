//! [`Leased`]: a value kept, with everything made along with it, for as long as someone holds it.

use std::fmt;
use std::ops::Deref;
use std::rc::{Rc, Weak};

use crate::runtime::{OwnerId, after_settle, dispose_owner, owner_scope};
use crate::untrack;

/// A value and the owner it was made under, shared as an [`Rc`] is: the signals, memos and effects its making created live until the last clone goes, and are freed with it once every write in progress has reached its effects.
///
/// It is for what outlives the run that made it, such as a row a memo lists and a view goes on drawing after the memo has listed others. Its owner is a child of the one active as it is made, which it resolves context through and which frees it, clones or not, when it is disposed itself.
///
/// Two are equal when they are clones of one, whatever they hold.
///
/// ```
/// use telar_reactive_core::{Leased, live_signal_count, signal};
///
/// let before = live_signal_count();
/// let row = Leased::new(|| signal(String::from("draft")));
/// let shown = row.clone();
/// drop(row);
/// assert_eq!(shown.get(), "draft");
/// drop(shown);
/// assert_eq!(live_signal_count(), before);
/// ```
pub struct Leased<T: 'static>(Rc<Lease<T>>);

struct Lease<T: 'static> {
    /// Taken as the lease ends, so the value goes while what its making created still stands.
    value: Option<T>,
    owner: OwnerId,
}

impl<T: 'static> Drop for Lease<T> {
    fn drop(&mut self) {
        let _owner = DisposedOnDrop(self.owner);
        drop(self.value.take());
    }
}

/// Disposes an owner as it drops, by an unwind too.
struct DisposedOnDrop(OwnerId);

impl Drop for DisposedOnDrop {
    fn drop(&mut self) {
        let owner = self.0;
        after_settle(move || dispose_owner(owner));
    }
}

impl<T: 'static> Leased<T> {
    /// Runs `make` under an owner of its own, subscribing nothing to what it reads.
    pub fn new(make: impl FnOnce() -> T) -> Self {
        untrack(|| Self::following(make))
    }

    /// Runs `make` as [`new`](Self::new) does, subscribing whatever runs this to what `make` reads, as a memo that makes the value again when that changes.
    pub fn following(make: impl FnOnce() -> T) -> Self {
        let scope = owner_scope();
        let owner = scope.id();
        let unmade = DisposedOnDrop(owner);
        let value = make();
        std::mem::forget(unmade);
        Self(Rc::new(Lease {
            value: Some(value),
            owner,
        }))
    }

    /// The owner the value was made under, for making more that goes with it.
    pub fn owner(&self) -> OwnerId {
        self.0.owner
    }

    /// A handle that does not keep the value, and gives it back while someone else does.
    pub fn downgrade(&self) -> WeakLeased<T> {
        WeakLeased(Rc::downgrade(&self.0))
    }
}

impl<T: 'static> Deref for Leased<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0
            .value
            .as_ref()
            .expect("a lease holds its value until the last clone goes")
    }
}

impl<T: 'static> Clone for Leased<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T: 'static> PartialEq for Leased<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: 'static> Eq for Leased<T> {}

impl<T: fmt::Debug + 'static> fmt::Debug for Leased<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Leased").field(&**self).finish()
    }
}

/// A [`Leased`] value without the hold on it: see [`Leased::downgrade`].
pub struct WeakLeased<T: 'static>(Weak<Lease<T>>);

impl<T: 'static> WeakLeased<T> {
    /// The value, or `None` once the last [`Leased`] has gone.
    pub fn upgrade(&self) -> Option<Leased<T>> {
        self.0.upgrade().map(Leased)
    }
}

impl<T: 'static> Clone for WeakLeased<T> {
    fn clone(&self) -> Self {
        Self(Weak::clone(&self.0))
    }
}

#[cfg(test)]
#[path = "leased.test.rs"]
mod tests;
