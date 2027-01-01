//! The page of a [`table`](crate::table) shown: which of its rows, in the order they are sorted, and what turning to another does.

use std::cell::Cell;
use std::rc::Rc;

use telar::{Binding, Memo, OwnerCell, Reactive, memo, signal};

use crate::collections::table::content::TableLine;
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
    /// How many lines come before those of the page shown.
    pub(crate) before: Memo<usize>,
    /// Whether a row may show something under it among the lines.
    details: Memo<bool>,
    /// Whether the page was turned to for a row of it to be gone to, which leaves the view to whoever asked.
    leads_to_a_row: OwnerCell<Rc<Cell<bool>>>,
}

/// Whether `line` takes a place on a page: what a row shows under it goes where the row does.
fn takes_a_place<K: RowKey, C: RowKey>(line: &Rc<TableLine<K, C>>) -> bool {
    line.shown_under().is_none()
}

/// Where among `rows` the one that is `nth` of those with a place on a page stands, or how many lines there are past the last: every line has one while none `details` a row.
fn place_of_nth<K: RowKey, C: RowKey>(rows: &Lines<K, C>, nth: usize, details: bool) -> usize {
    if !details {
        return nth.min(rows.len());
    }
    let mut placed = (0..rows.len()).filter(|&at| takes_a_place(&rows[at]));
    placed.nth(nth).unwrap_or(rows.len())
}

impl Paging {
    pub(crate) fn new<K: RowKey, C: RowKey>(
        asked: Option<Binding<usize>>,
        size: Reactive<usize>,
        rows: Memo<Lines<K, C>>,
        details: Memo<bool>,
    ) -> Self {
        let asked = asked.unwrap_or_else(|| signal(1).into());
        let size = memo(move || size.get().max(1));
        let pages = memo(move || {
            let places = rows.with(|rows| match details.get() {
                true => rows.iter().filter(|row| takes_a_place(row)).count(),
                false => rows.len(),
            });
            places.div_ceil(size.get()).max(1)
        });
        let shown = memo(move || asked.get().clamp(1, pages.get()));
        Self {
            asked,
            size,
            shown,
            pages,
            details,
            before: memo(move || {
                let nth = (shown.get() - 1) * size.get();
                rows.with(|rows| place_of_nth(rows, nth, details.get()))
            }),
            leads_to_a_row: OwnerCell::new(Rc::default()),
        }
    }

    /// The rows of the page shown.
    pub(crate) fn rows<K: RowKey, C: RowKey>(self, all: Memo<Lines<K, C>>) -> Memo<Lines<K, C>> {
        memo(move || {
            let end = self.shown.get() * self.size.get();
            all.with(|rows| {
                let page = self.before.get()..place_of_nth(rows, end, self.details.get());
                Collection::new(rows[page].to_vec())
            })
        })
    }

    /// Turns to the page of the line at `at` among `all`, for it to be gone to.
    pub(crate) fn turn_to_line<K: RowKey, C: RowKey>(&self, all: &Lines<K, C>, at: usize) {
        self.leads_to_a_row.get().set(true);
        let before = all[..at].iter().filter(|row| takes_a_place(row)).count();
        self.asked.set(before / self.size.peek() + 1);
    }

    /// Whether the page shown was turned to for a row of it, forgetting it.
    pub(crate) fn take_lead(&self) -> bool {
        self.leads_to_a_row.get().replace(false)
    }
}
