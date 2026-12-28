use crate::{Binding, Memo, Reactive, ReadSignal, RwSignal};

/// Where the rows of a windowed list come from: something that lends its items as a slice, so a list that keeps its own copy of them copies only the items that differ from the ones it holds.
///
/// A handle on a vector (a signal, a memo, a binding, a reading) lends the items it holds, and a closure lends the vector it returns.
///
/// ```
/// use telar_reactive_core::{RowSource, signal};
///
/// fn count<Item>(source: impl RowSource<Item>) -> usize {
///     source.lend(<[Item]>::len)
/// }
///
/// let names = signal(vec!["draft", "send"]);
/// assert_eq!(count(names), 2);
/// assert_eq!(count(move || names.get().into_iter().rev().collect()), 2);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` lends no rows",
    label = "neither a handle on a `Vec` of items nor a closure returning one",
    note = "hand the signal, memo, binding or reading that holds the `Vec`, or a closure returning it: `move || items.get()`"
)]
pub trait RowSource<Item>: 'static {
    /// Runs `read` on the items as they are now, subscribing the running derivation to what they are read from.
    fn lend<R>(&self, read: impl FnOnce(&[Item]) -> R) -> R;
}

impl<Item, F: Fn() -> Vec<Item> + 'static> RowSource<Item> for F {
    fn lend<R>(&self, read: impl FnOnce(&[Item]) -> R) -> R {
        read(&self())
    }
}

macro_rules! lends_what_it_holds {
    ($($handle:ident),* $(,)?) => {
        $(
            impl<Item: 'static> RowSource<Item> for $handle<Vec<Item>> {
                fn lend<R>(&self, read: impl FnOnce(&[Item]) -> R) -> R {
                    self.with(|items| read(items))
                }
            }
        )*
    };
}

lends_what_it_holds!(Binding, Memo, ReadSignal, RwSignal);

impl<Item: Clone + 'static> RowSource<Item> for Reactive<Vec<Item>> {
    fn lend<R>(&self, read: impl FnOnce(&[Item]) -> R) -> R {
        read(&self.get())
    }
}
