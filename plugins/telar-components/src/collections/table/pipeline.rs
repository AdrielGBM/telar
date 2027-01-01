//! What a [`table`](crate::table)'s rows go through between its markup and its view, each stage a memo over the one before: listed as they are declared, then ordered, then gathered in groups, then what the open ones show listed under them, those inside them too. A stage with nothing to do hands on the very list it was given.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::num::NonZeroU32;
use std::rc::Rc;

use telar::i18n::{CollationKey, collation_key};
use telar::{Binding, LayoutError, Memo, SortDirection, memo};

use crate::collections::table::content::{
    CellValue, Declared, LineKey, ListedColumn, Nesting, TableLine, check_cells, check_key,
};
use crate::collections::table::groups::{Group, GroupPath, Groups};
use crate::collections::table::table_state::TableSort;
use crate::shared::collection::Collection;
use crate::shared::declaring::{Refused, last_listed};
use crate::shared::rows::RowKey;

pub(crate) type Lines<K, C> = Collection<Rc<TableLine<K, C>>>;

/// What one cell sorts its row by, made ready to be compared with every other's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SortValue {
    Empty,
    Number(f64),
    Text(CollationKey),
}

impl SortValue {
    /// `self` against `other` in rows sorted in `direction`, which what holds nothing ends either way.
    pub(crate) fn compare(&self, other: &Self, direction: SortDirection) -> Ordering {
        let ascending = match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => {
                return (*self == Self::Empty).cmp(&(*other == Self::Empty));
            }
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
        };
        match direction {
            SortDirection::Ascending => ascending,
            SortDirection::Descending => ascending.reverse(),
        }
    }
}

impl From<CellValue> for SortValue {
    /// Reads the language in force for words, which are put in its order.
    fn from(value: CellValue) -> Self {
        match value {
            CellValue::Number(number) if !number.is_nan() => Self::Number(number),
            CellValue::Text(text) if !text.trim().is_empty() => Self::Text(collation_key(&text)),
            _ => Self::Empty,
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
            let mut columns = self
                .by
                .iter()
                .map(|(values, direction)| values[a].compare(&values[b], *direction));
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

/// The rows of `listed` in `ordered`'s order, under the row over each of the `groups` they stand in where there are any, a group `collapsed` showing none of its own, and after each that is `open` what it shows under it and those inside it, in the order `sort` puts them in among themselves, to any depth; `ordered` itself while none of the rows `nests`. Refused, as [`last_listed`] says, where the rows inside break what a table holds.
pub(crate) fn expanded<K: RowKey, C: RowKey>(
    listed: Memo<Declared<K, C>>,
    ordered: Memo<Lines<K, C>>,
    groups: Memo<Groups<K, C>>,
    sort: impl Fn() -> Vec<TableSort<C>> + 'static,
    nests: Memo<bool>,
    opened: Opening<K, C>,
) -> Result<Memo<Lines<K, C>>, LayoutError> {
    last_listed(move || {
        let top = ordered.get();
        if !nests.get() {
            return Ok(top);
        }
        let columns = listed.with(|listed| Rc::clone(&listed.columns));
        let (open, collapsed) = (opened.rows.get(), opened.collapsed.get());
        groups.with(|groups| {
            let mut opened = Opened {
                open: &open,
                collapsed: &collapsed,
                sort: sort(),
                columns: &columns,
                keys: HashSet::with_capacity(top.len()),
                lines: Vec::with_capacity(top.len()),
            };
            match groups.top() {
                Some(groups) => opened.list_groups(groups, None, NonZeroU32::MIN)?,
                None => opened.list(&top, None, NonZeroU32::MIN, 0)?,
            }
            Ok(Collection::new(opened.lines))
        })
    })
}

/// `rows` with `last` after them, or the very ones given where there is none.
pub(crate) fn ended_by<K: RowKey, C: RowKey>(
    rows: Lines<K, C>,
    last: Option<Rc<TableLine<K, C>>>,
) -> Lines<K, C> {
    match last {
        Some(last) => Collection::new(rows.iter().cloned().chain([last]).collect()),
        None => rows,
    }
}

/// Which rows of a table are open and which of its groups are not.
#[derive(Clone, Copy)]
pub(crate) struct Opening<K: RowKey, C: RowKey> {
    pub(crate) rows: Binding<HashSet<K>>,
    pub(crate) collapsed: Binding<HashSet<GroupPath<C>>>,
}

/// The rows of a table, those inside the open ones among them, as far as they are listed.
struct Opened<'a, K: RowKey, C: RowKey> {
    open: &'a HashSet<K>,
    collapsed: &'a HashSet<GroupPath<C>>,
    sort: Vec<TableSort<C>>,
    columns: &'a [Rc<ListedColumn<K, C>>],
    keys: HashSet<LineKey<K, C>>,
    lines: Vec<Rc<TableLine<K, C>>>,
}

impl<K: RowKey, C: RowKey> Opened<'_, K, C> {
    /// Lists a row over each of `groups`, standing inside `parent`, and under each not collapsed the groups in it or its rows.
    fn list_groups(
        &mut self,
        groups: &[Rc<Group<K, C>>],
        parent: Option<&Rc<TableLine<K, C>>>,
        level: NonZeroU32,
    ) -> Result<(), Refused> {
        for (at, group) in groups.iter().enumerate() {
            let line = Rc::new(TableLine::over(group).nested(Nesting {
                level,
                parent: parent.cloned(),
                at,
                among: groups.len(),
            }));
            self.lines.push(Rc::clone(&line));
            if self.collapsed.contains(&group.path) {
                continue;
            }
            let level = level.saturating_add(1);
            match group.inside.is_empty() {
                true => self.list(&group.rows, Some(&line), level, 0)?,
                false => self.list_groups(&group.inside, Some(&line), level)?,
            }
        }
        Ok(())
    }

    /// Lists `rows`, and under each open one what it shows, standing inside `parent` after the `ahead` lines listed there already.
    fn list(
        &mut self,
        rows: &[Rc<TableLine<K, C>>],
        parent: Option<&Rc<TableLine<K, C>>>,
        level: NonZeroU32,
        ahead: usize,
    ) -> Result<(), Refused> {
        for (at, row) in rows.iter().enumerate() {
            check_key(&mut self.keys, row.id.clone(), row)?;
            if parent.is_some_and(|parent| parent.row_key().is_some()) {
                check_cells(self.columns, row)?;
            }
            let line = Rc::new(row.nested(Nesting {
                level,
                parent: parent.cloned(),
                at: ahead + at,
                among: ahead + rows.len(),
            }));
            self.lines.push(Rc::clone(&line));
            let is_open = line.row_key().is_some_and(|key| self.open.contains(key));
            if is_open && line.opens() {
                let inside = Valued::of(line.rows_inside()?, self.sort.clone()).ordered();
                let (panel, level) = (line.panel_line()?, level.saturating_add(1));
                let ahead = usize::from(panel.is_some());
                if let Some(panel) = panel {
                    self.lines.push(Rc::new(panel.nested(Nesting {
                        level,
                        parent: Some(Rc::clone(&line)),
                        at: 0,
                        among: ahead + inside.len(),
                    })));
                }
                self.list(&inside, Some(&line), level, ahead)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "pipeline.cost.test.rs"]
mod cost_tests;
#[cfg(test)]
#[path = "pipeline.test.rs"]
mod tests;
