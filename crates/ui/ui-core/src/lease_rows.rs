//! [`lease_rows`]: a keyed map from the items of a source to what is made once for each of them, kept for as long as anyone holds it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use reactive_core::{Leased, Memo, ReadSignal, RwSignal, WeakLeased, memo, signal, untrack};

use crate::keyed_values::{RowItem, set_if_different};
use crate::row_keys::{Occurrences, hash_key};

/// One thing made per item that `source` reads, in the order of the items: `make` runs the first time an item's `key` is there, under an owner of its own and subscribing nothing to what it reads, and is handed a signal that follows the item while its key stays.
///
/// What was made for an item that goes lives on while anyone holds its lease, reading the last value the item had, as a row playing its exit does; if its key comes back meanwhile the same one is listed again rather than another made. Two items sharing a key get one each, told apart by their order.
///
/// The leases stand under the owner active here, which frees them all as it goes.
///
/// ```
/// use reactive_core::signal;
/// use telar_ui_core::lease_rows;
///
/// let todos = signal(vec![(1, "draft"), (2, "send")]);
/// let rows = lease_rows(move || todos.get(), |todo| todo.0, |todo| move || todo.get().1);
/// let first = rows.peek()[0].clone();
/// todos.set(vec![(2, "send"), (1, "review")]);
/// assert_eq!(first(), "review");
/// assert!(rows.peek()[1] == first);
/// ```
pub fn lease_rows<Item, Key, Made>(
    source: impl Fn() -> Vec<Item> + 'static,
    key: impl Fn(&Item) -> Key + 'static,
    make: impl Fn(ReadSignal<Item>) -> Made + 'static,
) -> Memo<Vec<Leased<Made>>>
where
    Item: RowItem,
    Key: Hash,
    Made: 'static,
{
    leased(source, move |item, _| hash_key(&key(item)), make)
}

/// [`lease_rows`] for items named by their place: what was made for a place follows whatever item is now there.
pub fn lease_places<Item, Made>(
    source: impl Fn() -> Vec<Item> + 'static,
    make: impl Fn(ReadSignal<Item>) -> Made + 'static,
) -> Memo<Vec<Leased<Made>>>
where
    Item: RowItem,
    Made: 'static,
{
    leased(source, |_, place| place as u64, make)
}

struct Entry<Item: 'static, Made: 'static> {
    item: RwSignal<Item>,
    made: WeakLeased<Made>,
}

fn leased<Item, Made>(
    source: impl Fn() -> Vec<Item> + 'static,
    keyer: impl Fn(&Item, usize) -> u64 + 'static,
    make: impl Fn(ReadSignal<Item>) -> Made + 'static,
) -> Memo<Vec<Leased<Made>>>
where
    Item: RowItem,
    Made: 'static,
{
    let entries: RefCell<HashMap<u64, Entry<Item, Made>>> = RefCell::default();
    memo(move || {
        let items = source();
        untrack(|| {
            let mut occurrences = Occurrences::new();
            let rows = items
                .into_iter()
                .enumerate()
                .map(|(place, item)| {
                    let key = occurrences.identify(keyer(&item, place));
                    let standing = entries
                        .borrow()
                        .get(&key)
                        .and_then(|entry| Some((entry.item, entry.made.upgrade()?)));
                    if let Some((held, made)) = standing {
                        set_if_different(held, &item);
                        return made;
                    }
                    let held = RefCell::new(None);
                    let made = Leased::new(|| {
                        let item = signal(item);
                        *held.borrow_mut() = Some(item);
                        make(item.read_only())
                    });
                    let item = held.into_inner().expect("a lease runs what makes it");
                    let entry = Entry {
                        item,
                        made: made.downgrade(),
                    };
                    entries.borrow_mut().insert(key, entry);
                    made
                })
                .collect();
            entries
                .borrow_mut()
                .retain(|_, entry| entry.made.upgrade().is_some());
            rows
        })
    })
}

#[cfg(test)]
#[path = "lease_rows.test.rs"]
mod tests;
