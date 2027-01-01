//! What the rows a [`table`](crate::table) shows of its own say, which no markup declares: the one over each group of its rows and the last, with their totals, in cells made as those of a declared row are and followed as its rows change.

use std::cell::RefCell;
use std::rc::Rc;

use telar::__markup::Leased;
use telar::{Children, Memo, Reactive, memo};

use crate::collections::table::cell_choice::counted_rows;
use crate::collections::table::content::{CellProps, CellValue, DeclaredCell, LineKey, TableLine};
use crate::collections::table::group_name::{GroupNameProps, group_name};
use crate::collections::table::groups::Gathered;
use crate::collections::table::table_state::{Column, Table};
use crate::shared::rows::RowKey;
use crate::strings;

/// A row of the table's own over some of its rows, in cells made as those of a declared row are.
pub(crate) struct Summary<K: RowKey, C: RowKey> {
    table: Table<K, C>,
    id: LineKey<K, C>,
    /// The rows it is over, as they last were once it is no longer shown.
    rows: Memo<Gathered<K, C>>,
}

impl<K: RowKey, C: RowKey> Clone for Summary<K, C> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            ..*self
        }
    }
}

/// What the row `id` says `rows`, those it is over, hold.
fn name_of<K: RowKey, C: RowKey>(id: &LineKey<K, C>, rows: &[Rc<TableLine<K, C>>]) -> String {
    let path = match id {
        LineKey::Group(path) => path,
        LineKey::Totals => return strings::text(strings::TOTAL),
        LineKey::Row(_) | LineKey::Panel(_) => return String::new(),
    };
    match path.steps().last() {
        None | Some((_, CellValue::Empty)) => strings::text(strings::NO_VALUE),
        Some((column, value)) => {
            let cell = rows.first().and_then(|first| first.cell(column));
            let said = cell.map(|cell| cell.text.get());
            let said = said.filter(|said| !said.trim().is_empty());
            said.unwrap_or_else(|| value.clone().in_words())
        }
    }
}

/// What the row `id` is called: what `rows`, those it is over, hold, and how many they are, or for the last that it is their total.
fn words_of<K: RowKey, C: RowKey>(id: &LineKey<K, C>, rows: &[Rc<TableLine<K, C>>]) -> String {
    if *id == LineKey::Totals {
        return name_of(id, rows);
    }
    let (name, rows) = (name_of(id, rows), counted_rows(rows.len()));
    strings::text_with(strings::GROUP_OF_ROWS, &[("name", &name), ("rows", &rows)])
}

/// What `column` comes to in `rows`.
fn sum_of<K: RowKey, C: RowKey>(column: &Column<K, C>, rows: &[Rc<TableLine<K, C>>]) -> String {
    column.said_of(rows.iter().map(|row| row.held_in(&column.key)).collect())
}

impl<K: RowKey, C: RowKey> Summary<K, C> {
    /// What it is called.
    pub(crate) fn words(&self) -> String {
        self.rows.with(|rows| words_of(&self.id, rows))
    }

    /// Its cell in `column`: what it is over where that `leads` the others, else what the column comes to in its rows.
    pub(crate) fn cell(&self, column: Leased<Column<K, C>>, leads: bool) -> DeclaredCell<C> {
        let props = CellProps::props().column(column.key.clone());
        match leads {
            true => {
                let (said, drawn) = (self.clone(), self.clone());
                let (size, counts) = (self.table.size(), self.id != LineKey::Totals);
                let named = Children::new(move || {
                    let (name, count) = (drawn.clone(), drawn.clone());
                    let props = GroupNameProps::props()
                        .size(size)
                        .name(Reactive::of(move || {
                            name.rows.with(|rows| name_of(&name.id, rows))
                        }))
                        .count(counts.then(|| {
                            Reactive::of(move || counted_rows(count.rows.with(|rows| rows.len())))
                        }));
                    Ok(vec![group_name(props.build())?])
                });
                let text = Reactive::of(move || said.words());
                DeclaredCell::made(props.text(text).children(named).build())
            }
            false => {
                let rows = self.rows;
                let text = memo(move || rows.with(|rows| sum_of(&column, rows)));
                let text = Reactive::of(move || text.get());
                DeclaredCell::made(props.text(text).build())
            }
        }
    }
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// What the cell in the column at `column` of `line` says now, of a row of the table's own.
    pub(crate) fn summed_text(&self, line: &TableLine<K, C>, column: usize) -> Option<String> {
        let rows = line.summed()?;
        Some(match column {
            0 => words_of(&line.id, rows),
            _ => sum_of(&self.columns.peek()[column], rows),
        })
    }

    /// What `line` sums up, for one of the table's own over some of its rows.
    pub(crate) fn summary_of(&self, line: &TableLine<K, C>) -> Option<Summary<K, C>> {
        let now = line.summed().cloned()?;
        let (counted, id) = (self.counted, line.id.clone());
        let last = RefCell::new(now);
        let rows = {
            let id = id.clone();
            memo(move || {
                counted.with(|counted| {
                    let at = counted.rows.position(&id);
                    if let Some(rows) = at.and_then(|at| counted.rows[at].summed()) {
                        last.replace(rows.clone());
                    }
                });
                last.borrow().clone()
            })
        };
        Some(Summary {
            table: *self,
            id,
            rows,
        })
    }
}
