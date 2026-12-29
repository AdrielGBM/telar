//! The value handles of a keyed reconcile: one signal per key, so an item that keeps its key follows what it now carries instead of being rebuilt for it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use reactive_core::{ReadSignal, RwSignal, on_cleanup, signal, untrack};

/// What a list asks of the items it holds rows for: a row is built from a clone of its item, and an item that comes back equal to the one its row holds leaves that row alone, holding the item it had.
///
/// Derive the comparison where every part has one. One written by hand covers everything a row reads of the item, its handlers included: a link compared by its title alone goes on opening the address it had. A part with no comparison of its own, such as a closure behind an `Rc`, is compared by pointer.
///
/// An item that shares state it changes in place, an `Rc<RefCell<Todo>>`, is always equal to itself, so its row is not woken: put another item in its place, or hold a signal in it for the row to read.
///
/// ```
/// use reactive_core::signal;
/// use layout_core::LayoutStyle;
/// use telar_ui_core::{Container, ReactiveList, box_item};
///
/// #[derive(Clone, PartialEq)]
/// struct Todo {
///     title: String,
/// }
///
/// let todos = signal(Vec::<Todo>::new());
/// ReactiveList::positional(LayoutStyle::new(), move || todos.get(), |_| {
///     Ok(box_item(Container::column(vec![])?))
/// });
/// ```
///
/// An item that cannot be compared is refused:
///
/// ```compile_fail,E0277
/// use reactive_core::signal;
/// use layout_core::LayoutStyle;
/// use telar_ui_core::{Container, ReactiveList, box_item};
///
/// #[derive(Clone)]
/// struct Todo {
///     title: String,
/// }
///
/// let todos = signal(Vec::<Todo>::new());
/// ReactiveList::positional(LayoutStyle::new(), move || todos.get(), |_| {
///     Ok(box_item(Container::column(vec![])?))
/// });
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the item of a list: a row is built from a clone of its item, and is woken only when the item differs from the one it holds",
    label = "add `#[derive(Clone, PartialEq)]` to this type",
    note = "where a part of it cannot be compared, implement `PartialEq` over everything a row reads of it, its handlers included"
)]
pub trait RowItem: Clone + PartialEq + 'static {}

#[diagnostic::do_not_recommend]
impl<Item: Clone + PartialEq + 'static> RowItem for Item {}

/// Moves `held` to `item` where it holds another value, copying nothing where it does not.
pub(crate) fn set_if_different<Item: RowItem>(held: RwSignal<Item>, item: &Item) {
    if untrack(|| held.peek_with(|held| held != item)) {
        held.set(item.clone());
    }
}

/// Each key's handle, with the token of the item that created it.
type Handles<Item> = HashMap<u64, (u64, RwSignal<Item>)>;

pub(crate) struct KeyedValues<Item: 'static> {
    values: Rc<RefCell<Handles<Item>>>,
    next_token: Rc<Cell<u64>>,
}

impl<Item: 'static> Clone for KeyedValues<Item> {
    fn clone(&self) -> Self {
        Self {
            values: Rc::clone(&self.values),
            next_token: Rc::clone(&self.next_token),
        }
    }
}

impl<Item: RowItem> KeyedValues<Item> {
    pub(crate) fn new() -> Self {
        Self {
            values: Rc::new(RefCell::new(HashMap::new())),
            next_token: Rc::new(Cell::new(0)),
        }
    }

    /// Moves the handle of the item under `key`, if one is built and holds another value, to `item`: called before the reuse decision, so an item keeping its key sees the value it now carries.
    pub(crate) fn sync(&self, item: &Item, key: u64) {
        let existing = self.values.borrow().get(&key).map(|(_, value)| *value);
        if let Some(existing) = existing {
            set_if_different(existing, item);
        }
    }

    /// A handle on `item` for the item being built under `key`, created in that build so it belongs to the item's owner and is freed with it.
    pub(crate) fn hold(&self, item: Item, key: u64) -> ReadSignal<Item> {
        let token = self
            .next_token
            .replace(self.next_token.get().wrapping_add(1));
        let held = signal(item);
        self.values.borrow_mut().insert(key, (token, held));
        let values = Rc::downgrade(&self.values);
        // The token tells this cleanup whether the entry is still its own: a key rebuilt before the old item is disposed holds a newer handle.
        on_cleanup(move || {
            let Some(values) = values.upgrade() else {
                return;
            };
            let mut values = values.borrow_mut();
            if values.get(&key).is_some_and(|(owner, _)| *owner == token) {
                values.remove(&key);
            }
        });
        held.read_only()
    }
}

#[cfg(test)]
#[path = "keyed_values.test.rs"]
mod tests;

#[cfg(test)]
#[path = "keyed_values.shared.test.rs"]
mod shared_tests;
