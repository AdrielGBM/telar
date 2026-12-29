//! The order a [`table`](crate::table)'s rows are shown in.

use std::rc::Rc;

use telar::SortDirection;

use crate::collections::table::content::{ColumnDecl, SortKey, TableLine};
use crate::collections::table::table_state::TableSort;
use crate::shared::collection::Collection;
use crate::shared::rows::RowKey;

/// Which of `columns` the rows are sorted by, and which way, while `sort` names one of them.
pub(crate) fn sorted_column(
    columns: &[Rc<ColumnDecl>],
    sort: Option<&TableSort>,
) -> Option<(usize, SortDirection)> {
    let sort = sort?;
    let index = columns.iter().position(|column| column.id == sort.column)?;
    Some((index, sort.direction))
}

/// The rows as the markup lists them, with what each one's cell in the sorted column sorts by, reading nothing of any other: equal while they would sort the same, so an edit that leaves the keys as they were sorts nothing again.
#[derive(Clone, PartialEq)]
pub(crate) struct Order<K: RowKey> {
    rows: Collection<Rc<TableLine<K>>>,
    by: Option<(Vec<SortKey>, SortDirection)>,
}

impl<K: RowKey> Order<K> {
    pub(crate) fn of(
        rows: Collection<Rc<TableLine<K>>>,
        column: Option<(usize, SortDirection)>,
    ) -> Self {
        let by = column.map(|(column, direction)| {
            let key = |row: &Rc<TableLine<K>>| row.sort_key(column);
            let none = || SortKey::Text(String::new());
            let keys = rows.iter().map(|row| key(row).unwrap_or_else(none));
            (keys.collect(), direction)
        });
        Self { rows, by }
    }

    /// The rows in that order, those that sort the same as they were listed.
    pub(crate) fn sorted(&self) -> Collection<Rc<TableLine<K>>> {
        let Some((keys, direction)) = &self.by else {
            return self.rows.clone();
        };
        let mut places: Vec<usize> = (0..keys.len()).collect();
        places.sort_by(|&a, &b| match direction {
            SortDirection::Ascending => keys[a].compare(&keys[b]),
            SortDirection::Descending => keys[b].compare(&keys[a]),
        });
        let rows = places.into_iter().map(|at| Rc::clone(&self.rows[at]));
        Collection::new(rows.collect())
    }
}
