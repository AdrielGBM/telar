//! [`CellRanges`], the cells of a [`table`](crate::table) that are chosen, and where those that are shown stand.

use std::ops::RangeInclusive;

/// Which rows or which columns of a table a [`CellRange`] runs through, by key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellSpan<T> {
    /// Every one, whichever come and go.
    All,
    /// From the one to the other, both among them and in either order, with whatever stands between the two as the table shows them. None while the table shows either of them no longer, until it does again.
    Between(T, T),
}

impl<T: Clone> CellSpan<T> {
    fn only(key: &T) -> Self {
        Self::Between(key.clone(), key.clone())
    }

    /// Runs on to `key` from where it started, or through every one still.
    fn stretch(&mut self, key: &T) {
        if let Self::Between(_, end) = self {
            *end = key.clone();
        }
    }

    /// Where it runs among `count` that stand where `place` says.
    fn places(
        &self,
        count: usize,
        place: impl Fn(&T) -> Option<usize>,
    ) -> Option<RangeInclusive<usize>> {
        match self {
            Self::All => Some(0..=count.checked_sub(1)?),
            Self::Between(from, to) => {
                let (from, to) = (place(from)?, place(to)?);
                Some(from.min(to)..=from.max(to))
            }
        }
    }
}

/// A block of cells of a table: those of some of its rows in some of its columns, `K` naming the rows and `C` the columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellRange<K, C> {
    /// Its rows, the first of the two that bound them being the one it is stretched from.
    pub rows: CellSpan<K>,
    /// Its columns, likewise.
    pub columns: CellSpan<C>,
    /// Whether its cells are taken out of those the ranges before it choose, rather than chosen.
    pub takes_away: bool,
}

impl<K: Clone, C: Clone> CellRange<K, C> {
    /// The cells of `rows` in `columns`, chosen.
    pub fn new(rows: CellSpan<K>, columns: CellSpan<C>) -> Self {
        Self {
            rows,
            columns,
            takes_away: false,
        }
    }

    /// The cell of `row` in `column`, chosen.
    pub fn cell(row: &K, column: &C) -> Self {
        Self::new(CellSpan::only(row), CellSpan::only(column))
    }

    /// Every cell of `row`, chosen.
    pub fn row(row: &K) -> Self {
        Self::new(CellSpan::only(row), CellSpan::All)
    }

    /// Every cell of `column`, chosen.
    pub fn column(column: &C) -> Self {
        Self::new(CellSpan::All, CellSpan::only(column))
    }

    /// Every cell of the table, chosen.
    pub fn every() -> Self {
        Self::new(CellSpan::All, CellSpan::All)
    }
}

/// The cells of a [`table`](crate::table) chosen, which its [`cell_selection`](crate::TableProps::cell_selection) is bound to: ranges of them, each choosing its cells or taking them away from those the ranges before it chose, so the last that holds a cell says whether it is. The last is the one Shift stretches.
///
/// They name the rows and the columns at their corners rather than hold every cell, so they stay on them as the rows are sorted, turned to another page or fetched again and as columns move, and go on holding whatever stands between.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellRanges<K, C>(Vec<CellRange<K, C>>);

impl<K, C> Default for CellRanges<K, C> {
    /// No cell.
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K, C> From<CellRange<K, C>> for CellRanges<K, C> {
    fn from(range: CellRange<K, C>) -> Self {
        Self(vec![range])
    }
}

impl<K, C> FromIterator<CellRange<K, C>> for CellRanges<K, C> {
    fn from_iter<I: IntoIterator<Item = CellRange<K, C>>>(ranges: I) -> Self {
        Self(ranges.into_iter().collect())
    }
}

impl<K, C> CellRanges<K, C> {
    /// The ranges, in the order each chose its cells or took them away.
    pub fn ranges(&self) -> &[CellRange<K, C>] {
        &self.0
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<K: Clone + PartialEq, C: Clone + PartialEq> CellRanges<K, C> {
    /// Adds `range` after the others, in place of one with the same corners.
    pub fn push(&mut self, range: CellRange<K, C>) {
        self.0
            .retain(|held| (&held.rows, &held.columns) != (&range.rows, &range.columns));
        self.0.push(range);
    }

    /// Stretches the last range to the cell `to` from where it started.
    pub(crate) fn stretch(&mut self, to: (&K, &C)) {
        if let Some(last) = self.0.last_mut() {
            last.rows.stretch(to.0);
            last.columns.stretch(to.1);
        }
    }
}

/// The cells one range holds among those shown, by where they stand.
#[derive(Clone, PartialEq)]
pub(crate) struct Block {
    pub(crate) rows: RangeInclusive<usize>,
    pub(crate) columns: RangeInclusive<usize>,
    takes_away: bool,
}

impl Block {
    /// Whether it chooses its cells rather than take them away.
    pub(crate) fn chooses(&self) -> bool {
        !self.takes_away
    }

    fn holds(&self, row: usize, column: usize) -> bool {
        self.rows.contains(&row) && self.columns.contains(&column)
    }
}

/// The cells chosen among those of `rows` rows and `columns` columns that stand where each is asked for.
#[derive(Clone, PartialEq, Default)]
pub(crate) struct Chosen(Vec<Option<Block>>);

impl Chosen {
    /// The cells `ranges` choose of the rows `rows` counts and places, in the columns `columns` does.
    pub(crate) fn of<K: Clone, C: Clone>(
        ranges: &CellRanges<K, C>,
        rows: (usize, &dyn Fn(&K) -> Option<usize>),
        columns: (usize, &dyn Fn(&C) -> Option<usize>),
    ) -> Self {
        let block = |range: &CellRange<K, C>| {
            Some(Block {
                rows: range.rows.places(rows.0, rows.1)?,
                columns: range.columns.places(columns.0, columns.1)?,
                takes_away: range.takes_away,
            })
        };
        Self(ranges.0.iter().map(block).collect())
    }

    pub(crate) fn holds(&self, row: usize, column: usize) -> bool {
        let mut last_first = self.0.iter().rev().flatten();
        let last = last_first.find(|block| block.holds(row, column));
        last.is_some_and(Block::chooses)
    }

    /// The blocks that choose cells, in order.
    pub(crate) fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.0.iter().flatten().filter(|block| block.chooses())
    }

    /// The block of the last range, `None` where it holds nothing shown.
    pub(crate) fn last(&self) -> Option<&Block> {
        self.0.last()?.as_ref()
    }
}

#[cfg(test)]
#[path = "cell_ranges.test.rs"]
mod tests;
