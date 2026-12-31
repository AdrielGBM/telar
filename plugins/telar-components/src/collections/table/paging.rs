//! The page of a [`table`](crate::table) shown: which of its rows, in the order they are sorted, and what turning to another does.

use std::cell::Cell;
use std::rc::Rc;

use telar::{Binding, Memo, OwnerCell, Reactive, memo, signal};

use crate::collections::table::pipeline::Lines;
use crate::shared::collection::Collection;
use crate::shared::rows::RowKey;

/// The page a table shows, out of as many as its rows take.
#[derive(Clone, Copy)]
pub(crate) struct Paging {
    asked: Binding<usize>,
    size: Memo<usize>,
    /// The page shown, counted from one: the one asked for, or the last there is.
    pub(crate) shown: Memo<usize>,
    /// How many pages the rows take, one at least.
    pub(crate) pages: Memo<usize>,
    /// Whether the page was turned to for a row of it to be gone to, which leaves the view to whoever asked.
    leads_to_a_row: OwnerCell<Rc<Cell<bool>>>,
}

impl Paging {
    pub(crate) fn new<K: RowKey, C: RowKey>(
        asked: Option<Binding<usize>>,
        size: Reactive<usize>,
        rows: Memo<Lines<K, C>>,
    ) -> Self {
        let asked = asked.unwrap_or_else(|| signal(1).into());
        let size = memo(move || size.get().max(1));
        let pages = memo(move || rows.with(|rows| rows.len()).div_ceil(size.get()).max(1));
        Self {
            asked,
            size,
            shown: memo(move || asked.get().clamp(1, pages.get())),
            pages,
            leads_to_a_row: OwnerCell::new(Rc::default()),
        }
    }

    /// How many rows come before those of the page shown.
    pub(crate) fn before(&self) -> usize {
        (self.shown.get() - 1) * self.size.get()
    }

    /// The rows of the page shown.
    pub(crate) fn rows<K: RowKey, C: RowKey>(self, all: Memo<Lines<K, C>>) -> Memo<Lines<K, C>> {
        memo(move || {
            let page = (self.before(), self.size.get());
            all.with(|rows| {
                let page = rows.iter().skip(page.0).take(page.1);
                Collection::new(page.map(Rc::clone).collect())
            })
        })
    }

    /// Turns to the page of the row at `at` among them all, for it to be gone to.
    pub(crate) fn turn_to_row(&self, at: usize) {
        self.leads_to_a_row.get().set(true);
        self.asked.set(at / self.size.peek() + 1);
    }

    /// Whether the page shown was turned to for a row of it, forgetting it.
    pub(crate) fn take_lead(&self) -> bool {
        self.leads_to_a_row.get().replace(false)
    }
}
