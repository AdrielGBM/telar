//! [`lease_rows`]: a keyed map from the items of a source to what is made once for each of them, kept for as long as anyone holds it; and [`lease_branch`], the same for the one branch a source answers.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;

use reactive_core::{
    Leased, Memo, ReadSignal, RowSource, RwSignal, WeakLeased, memo, signal, untrack,
};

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
    source: impl RowSource<Item>,
    key: impl Fn(&Item) -> Key + 'static,
    make: impl Fn(ReadSignal<Item>) -> Made + 'static,
) -> Memo<Vec<Leased<Made>>>
where
    Item: RowItem,
    Key: Hash,
    Made: 'static,
{
    let leases = Leases::new(make);
    memo(move || {
        source.lend(|items| {
            let keys: Vec<u64> = items.iter().map(|item| hash_key(&key(item))).collect();
            leases.take(keys.into_iter().zip(&*items))
        })
    })
}

/// [`lease_rows`] for items named by their place: what was made for a place follows whatever item is now there.
pub fn lease_places<Item, Made>(
    source: impl RowSource<Item>,
    make: impl Fn(ReadSignal<Item>) -> Made + 'static,
) -> Memo<Vec<Leased<Made>>>
where
    Item: RowItem,
    Made: 'static,
{
    let leases = Leases::new(make);
    memo(move || source.lend(|items| leases.take((0u64..).zip(&*items))))
}

/// The one thing made for the branch `source` answers now, as [`lease_rows`] makes one per item: `make` runs again only as another branch is taken, and is handed a signal that follows what the branch holds while it stays.
pub fn lease_branch<Which, Held, Made>(
    source: impl Fn() -> (Which, Held) + 'static,
    make: impl Fn(ReadSignal<Held>) -> Made + 'static,
) -> Memo<Leased<Made>>
where
    Which: Hash,
    Held: RowItem,
    Made: 'static,
{
    let leases = Leases::new(make);
    memo(move || {
        let (which, held) = source();
        leases
            .take(std::iter::once((hash_key(&which), &held)))
            .pop()
            .expect("one branch is taken")
    })
}

struct Entry<Item: 'static, Made: 'static> {
    item: RwSignal<Item>,
    made: WeakLeased<Made>,
}

/// What `make` made for each key someone still holds the lease of.
struct Leases<Item: 'static, Made: 'static, Make> {
    make: Make,
    entries: RefCell<HashMap<u64, Entry<Item, Made>>>,
}

impl<Item: RowItem, Made: 'static, Make: Fn(ReadSignal<Item>) -> Made> Leases<Item, Made, Make> {
    fn new(make: Make) -> Self {
        Self {
            make,
            entries: RefCell::default(),
        }
    }

    /// The lease of each of `items`, by its key: the one standing, its item brought up to date, or one made now.
    fn take<'a>(&self, items: impl Iterator<Item = (u64, &'a Item)>) -> Vec<Leased<Made>> {
        untrack(|| {
            let mut occurrences = Occurrences::new();
            let rows = items
                .map(|(key, item)| self.one(occurrences.identify(key), item))
                .collect();
            self.entries
                .borrow_mut()
                .retain(|_, entry| entry.made.upgrade().is_some());
            rows
        })
    }

    fn one(&self, key: u64, item: &Item) -> Leased<Made> {
        let standing = self
            .entries
            .borrow()
            .get(&key)
            .and_then(|entry| Some((entry.item, entry.made.upgrade()?)));
        if let Some((held, made)) = standing {
            set_if_different(held, item);
            return made;
        }
        let held = Cell::new(None);
        let made = Leased::new(|| {
            let item = signal(item.clone());
            held.set(Some(item));
            (self.make)(item.read_only())
        });
        let entry = Entry {
            item: held.take().expect("a lease runs what makes it"),
            made: made.downgrade(),
        };
        self.entries.borrow_mut().insert(key, entry);
        made
    }
}

#[cfg(test)]
#[path = "lease_rows.test.rs"]
mod tests;
