use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use reactive_core::{ReadSignal, effect, on_cleanup};
use test_generated::{Strategy, any, collection, prop_oneof};

/// An item: the key it is told apart by, which others may share, and what its row reads.
pub(crate) type Item = (u8, u8);

/// What happens to the items of a list, a place counted round the ones there are.
#[derive(Clone, Debug)]
pub(crate) enum Edit {
    Insert(usize, Item),
    Remove(usize),
    Move(usize, usize),
    Replace(usize, u8),
    Clear,
    All(Vec<Item>),
}

impl Edit {
    pub(crate) fn apply(&self, items: &mut Vec<Item>) {
        let count = items.len();
        match self {
            Self::Insert(at, item) => items.insert(at % (count + 1), *item),
            Self::All(all) => items.clone_from(all),
            _ if count == 0 => {}
            Self::Remove(at) => drop(items.remove(at % count)),
            Self::Move(from, to) => {
                let item = items.remove(from % count);
                items.insert(to % count, item);
            }
            Self::Replace(at, value) => items[at % count].1 = *value,
            Self::Clear => items.clear(),
        }
    }
}

/// Few enough keys that they repeat now and then.
pub(crate) fn items(most: usize) -> impl Strategy<Value = Vec<Item>> {
    collection::vec((0..40u8, any::<u8>()), 0..most)
}

pub(crate) fn edits(most: usize) -> impl Strategy<Value = Edit> {
    let at = move || 0..most;
    prop_oneof![
        4 => (at(), (0..40u8, any::<u8>())).prop_map(|(at, item)| Edit::Insert(at, item)),
        3 => at().prop_map(Edit::Remove),
        3 => (at(), at()).prop_map(|(from, to)| Edit::Move(from, to)),
        3 => (at(), any::<u8>()).prop_map(|(at, value)| Edit::Replace(at, value)),
        1 => test_generated::Just(Edit::Clear),
        1 => items(most).prop_map(Edit::All),
    ]
}

/// The items as a list tells them apart: by key, and among those sharing one, by which of them it is.
pub(crate) fn told_apart(items: &[Item]) -> Vec<((u8, usize), Item)> {
    let mut seen = HashMap::new();
    let told = items.iter().map(|&item| {
        let nth = seen.entry(item.0).or_insert(0);
        *nth += 1;
        ((item.0, *nth), item)
    });
    told.collect()
}

pub(crate) struct Row {
    pub(crate) item: ReadSignal<Item>,
    /// How many times it was told its item changed, counting the first.
    pub(crate) woken: Rc<Cell<usize>>,
    pub(crate) disposed: Rc<Cell<usize>>,
}

/// Every row a list ever built, in the order it built them.
#[derive(Clone, Default)]
pub(crate) struct Built(Rc<RefCell<Vec<Row>>>);

impl Built {
    /// Records the row being built for `item`, and answers which one it is.
    pub(crate) fn record(&self, item: ReadSignal<Item>) -> usize {
        let (woken, disposed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (wakes, gone) = (Rc::clone(&woken), Rc::clone(&disposed));
        effect(move || {
            item.get();
            wakes.set(wakes.get() + 1);
        });
        on_cleanup(move || gone.set(gone.get() + 1));
        let mut rows = self.0.borrow_mut();
        rows.push(Row {
            item,
            woken,
            disposed,
        });
        rows.len() - 1
    }

    pub(crate) fn with<R>(&self, row: usize, read: impl FnOnce(&Row) -> R) -> R {
        read(&self.0.borrow()[row])
    }

    pub(crate) fn woken(&self, row: usize) -> usize {
        self.with(row, |row| row.woken.get())
    }

    /// Holds that `standing` are the rows alive, and that every other was disposed of once.
    pub(crate) fn assert_only_alive(&self, standing: &[usize]) {
        for (which, row) in self.0.borrow().iter().enumerate() {
            let expected = usize::from(!standing.contains(&which));
            assert_eq!(row.disposed.get(), expected, "row {which} disposed of");
        }
    }
}
