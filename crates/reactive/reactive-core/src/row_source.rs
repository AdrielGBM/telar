use std::ops::Deref;
use std::rc::Rc;

use crate::{Binding, Memo, Reactive, ReadSignal, RwSignal};

/// Where the rows of a list come from: something that lends its items as they are now, so a list copies only the items it has to.
///
/// A handle (a signal, a memo, a binding, a reading) on a vector lends the items it holds, one on an `Rc` of a vector lends the `Rc`, which a list keeps instead of copying the items, and a closure lends the vector it returns.
///
/// ```
/// use std::rc::Rc;
///
/// use telar_reactive_core::{RowSource, signal};
///
/// fn count<Item>(source: impl RowSource<Item>) -> usize {
///     source.lend(|rows| rows.len())
/// }
///
/// let names = signal(vec!["draft", "send"]);
/// assert_eq!(count(names), 2);
/// assert_eq!(count(signal(Rc::new(names.get()))), 2);
/// assert_eq!(count(move || names.get().into_iter().rev().collect()), 2);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` lends no rows",
    label = "neither a handle on a `Vec` of items, or on an `Rc` of one, nor a closure returning a `Vec`",
    note = "hand the signal, memo, binding or reading that holds the items, or a closure returning them: `move || items.get()`"
)]
pub trait RowSource<Item>: 'static {
    /// Runs `read` on the items as they are now, subscribing the running derivation to what they are read from.
    fn lend<R>(&self, read: impl FnOnce(LentRows<'_, Item>) -> R) -> R;
}

/// The items a [`RowSource`] lends, read as the slice of them, with whose they are: what tells a list that keeps them whether it has to copy them.
pub enum LentRows<'a, Item> {
    /// Made for this reading, and the reader's to keep.
    Given(Vec<Item>),
    /// Held by the source, which is lending them for this reading alone.
    Held(&'a [Item]),
    /// Held by whoever has the `Rc`, for as long as they have it.
    Shared(&'a Rc<Vec<Item>>),
}

impl<Item> Deref for LentRows<'_, Item> {
    type Target = [Item];

    fn deref(&self) -> &[Item] {
        match self {
            Self::Given(items) => items,
            Self::Held(items) => items,
            Self::Shared(items) => items,
        }
    }
}

impl<Item: Clone> LentRows<'_, Item> {
    /// The items to keep past the reading, copied only where the source goes on holding them for itself.
    pub fn kept(self) -> Rc<Vec<Item>> {
        match self {
            Self::Given(items) => Rc::new(items),
            Self::Held(items) => Rc::new(items.to_vec()),
            Self::Shared(items) => Rc::clone(items),
        }
    }
}

impl<Item, F: Fn() -> Vec<Item> + 'static> RowSource<Item> for F {
    fn lend<R>(&self, read: impl FnOnce(LentRows<'_, Item>) -> R) -> R {
        read(LentRows::Given(self()))
    }
}

macro_rules! lends_what_it_holds {
    ($($handle:ident),* $(,)?) => {
        $(
            impl<Item: 'static> RowSource<Item> for $handle<Vec<Item>> {
                fn lend<R>(&self, read: impl FnOnce(LentRows<'_, Item>) -> R) -> R {
                    self.with(|items| read(LentRows::Held(items)))
                }
            }

            impl<Item: 'static> RowSource<Item> for $handle<Rc<Vec<Item>>> {
                fn lend<R>(&self, read: impl FnOnce(LentRows<'_, Item>) -> R) -> R {
                    self.with(|items| read(LentRows::Shared(items)))
                }
            }
        )*
    };
}

lends_what_it_holds!(Binding, Memo, ReadSignal, RwSignal);

impl<Item: Clone + 'static> RowSource<Item> for Reactive<Vec<Item>> {
    fn lend<R>(&self, read: impl FnOnce(LentRows<'_, Item>) -> R) -> R {
        read(LentRows::Given(self.get()))
    }
}

impl<Item: 'static> RowSource<Item> for Reactive<Rc<Vec<Item>>> {
    fn lend<R>(&self, read: impl FnOnce(LentRows<'_, Item>) -> R) -> R {
        read(LentRows::Shared(&self.get()))
    }
}

#[cfg(test)]
#[path = "row_source.test.rs"]
mod tests;
