//! What a [`table`](crate::table)'s rows go through between its markup and its view, each stage a memo over the one before: listed as they are declared, then ordered. A stage with nothing to do hands on the very list it was given.

use std::cmp::Ordering;
use std::rc::Rc;

use telar::{Memo, SortDirection, memo};

use crate::collections::table::content::{Declared, SortKey, TableLine};
use crate::collections::table::table_state::TableSort;
use crate::shared::collection::Collection;
use crate::shared::rows::RowKey;

pub(crate) type Lines<K, C> = Collection<Rc<TableLine<K, C>>>;

/// What one cell sorts its row by, made ready to be compared with every other's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SortValue {
    Number(f64),
    Text { folded: String, said: String },
}

impl SortValue {
    /// `self` against `other`, ascending.
    pub(crate) fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Number(_), Self::Text { .. }) => Ordering::Less,
            (Self::Text { .. }, Self::Number(_)) => Ordering::Greater,
            (
                Self::Text { folded, said },
                Self::Text {
                    folded: other_folded,
                    said: other_said,
                },
            ) => folded.cmp(other_folded).then_with(|| said.cmp(other_said)),
        }
    }
}

impl From<SortKey> for SortValue {
    fn from(key: SortKey) -> Self {
        match key {
            SortKey::Number(number) => Self::Number(number),
            SortKey::Text(said) => Self::Text {
                folded: said.to_lowercase(),
                said,
            },
        }
    }
}

/// The rows as they were listed, with what each one sorts by, reading nothing of any other column: equal while they would sort the same, so an edit that leaves the values as they were sorts nothing again.
struct Valued<K: RowKey, C: RowKey> {
    rows: Lines<K, C>,
    /// For each column sorted by, the first before the rest, what each row holds in it and which way it sorts them.
    by: Vec<(Vec<Rc<SortValue>>, SortDirection)>,
}

impl<K: RowKey, C: RowKey> Clone for Valued<K, C> {
    fn clone(&self) -> Self {
        Self {
            rows: self.rows.clone(),
            by: self.by.clone(),
        }
    }
}

impl<K: RowKey, C: RowKey> PartialEq for Valued<K, C> {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows && self.by == other.by
    }
}

impl<K: RowKey, C: RowKey> Valued<K, C> {
    fn of(rows: Lines<K, C>, sort: Vec<TableSort<C>>) -> Self {
        let by = sort.into_iter().map(|TableSort { column, direction }| {
            let values = rows.iter().map(|row| row.sort_value(&column));
            (values.collect(), direction)
        });
        let by = by.collect();
        Self { rows, by }
    }

    /// The rows in that order, those that sort the same as they were listed.
    fn ordered(&self) -> Lines<K, C> {
        if self.by.is_empty() {
            return self.rows.clone();
        }
        let mut places: Vec<usize> = (0..self.rows.len()).collect();
        places.sort_by(|&a, &b| {
            let mut columns = self.by.iter().map(|(values, direction)| match direction {
                SortDirection::Ascending => values[a].compare(&values[b]),
                SortDirection::Descending => values[b].compare(&values[a]),
            });
            columns
                .find(|order| order.is_ne())
                .unwrap_or(Ordering::Equal)
        });
        let rows = places.into_iter().map(|at| Rc::clone(&self.rows[at]));
        Collection::new(rows.collect())
    }
}

/// The rows of `listed` in the order `sort` asks for, or as they were listed while it asks for none.
pub(crate) fn ordered<K: RowKey, C: RowKey>(
    listed: Memo<Declared<K, C>>,
    sort: impl Fn() -> Vec<TableSort<C>> + 'static,
) -> Memo<Lines<K, C>> {
    let valued = memo(move || Valued::of(listed.with(|listed| listed.rows.clone()), sort()));
    memo(move || valued.with(Valued::ordered))
}

#[cfg(test)]
#[path = "pipeline.cost.test.rs"]
mod cost_tests;
#[cfg(test)]
#[path = "pipeline.test.rs"]
mod tests;
