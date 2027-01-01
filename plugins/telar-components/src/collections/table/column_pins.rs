//! The columns of a [`table`](crate::table) held at an edge of its view while the others scroll between them: which they are, how far from that edge each stands, and what pinning one does.

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use telar::__markup::Leased;
use telar::{Axis, Binding, Direction, Memo, Rect, memo};

use crate::collections::table::column_order::{Arranged, LineEnd, ListedColumns};
use crate::collections::table::content::NarrowPlace;
use crate::collections::table::list_form::ListPlace;
use crate::collections::table::table_state::{
    Column, ColumnWidths, Table, bar_lane, least_width_of,
};
use crate::shared::rows::{RowKey, RowPlaces};
use crate::strings;

/// The columns of a [`table`](crate::table) held at either edge of its view while the others scroll between them, by key: what its [`pinned`](crate::TableProps::pinned) is bound to. A key named at both edges is held at the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnPins<C> {
    /// Those at the edge a line is read from, in the order they stand, the one at the edge first.
    pub start: Vec<C>,
    /// Those at the edge a line is read to, in the order they stand, the one at the edge last.
    pub end: Vec<C>,
}

impl<C> Default for ColumnPins<C> {
    /// No column.
    fn default() -> Self {
        Self {
            start: Vec::new(),
            end: Vec::new(),
        }
    }
}

impl<C: RowKey> ColumnPins<C> {
    /// The edge `column` is held at, `None` where it scrolls with the others.
    fn edge_of(&self, column: &C) -> Option<LineEnd> {
        match (self.start.contains(column), self.end.contains(column)) {
            (true, _) => Some(LineEnd::Start),
            (false, true) => Some(LineEnd::End),
            (false, false) => None,
        }
    }

    pub(crate) fn at_mut(&mut self, edge: LineEnd) -> &mut Vec<C> {
        match edge {
            LineEnd::Start => &mut self.start,
            LineEnd::End => &mut self.end,
        }
    }

    /// The same with `column` held at `edge`, inside those there already, or at neither.
    fn with(&self, column: &C, edge: Option<LineEnd>) -> Self {
        let others = |keys: &[C]| keys.iter().filter(|key| *key != column).cloned().collect();
        let mut pins = Self {
            start: others(&self.start),
            end: others(&self.end),
        };
        match edge {
            Some(LineEnd::Start) => pins.start.push(column.clone()),
            Some(LineEnd::End) => pins.end.insert(0, column.clone()),
            None => {}
        }
        pins
    }
}

/// The columns of a table in the order they stand in, those pinned at either edge at that end of them.
pub(crate) struct Arrangement<K: 'static, C: RowKey> {
    pub(crate) columns: ListedColumns<K, C>,
    /// How many are pinned at the start.
    start: usize,
    /// How many are pinned at the end.
    end: usize,
    /// How many of them the rows of a list show, the first ones, `None` in a table drawn as columns, which shows all.
    listed: Option<usize>,
}

impl<K, C: RowKey> Clone for Arrangement<K, C> {
    fn clone(&self) -> Self {
        Self {
            columns: Rc::clone(&self.columns),
            ..*self
        }
    }
}

impl<K, C: RowKey> PartialEq for Arrangement<K, C> {
    fn eq(&self, other: &Self) -> bool {
        (self.start, self.end, self.listed) == (other.start, other.end, other.listed)
            && self.columns == other.columns
    }
}

impl<K: RowKey, C: RowKey> Arrangement<K, C> {
    /// `columns` with those `pins` names moved to the edge it holds them at, or the very ones given while it names none of them.
    pub(crate) fn of(columns: ListedColumns<K, C>, pins: &ColumnPins<C>) -> Self {
        let mut held = HashSet::new();
        let mut shown = |keys: &[C]| {
            let place = |key: &C| columns.iter().position(|column| column.key == *key);
            let places = keys.iter().filter_map(place);
            Vec::from_iter(places.filter(|at| held.insert(*at)))
        };
        let (start, end) = (shown(&pins.start), shown(&pins.end));
        if start.is_empty() && end.is_empty() {
            return Self {
                columns,
                start: 0,
                end: 0,
                listed: None,
            };
        }
        let between = (0..columns.len()).filter(|at| !held.contains(at));
        let places = start.iter().copied().chain(between);
        let places = places.chain(end.iter().copied());
        Self {
            columns: places.map(|at| Rc::clone(&columns[at])).collect(),
            start: start.len(),
            end: end.len(),
            listed: None,
        }
    }

    /// The same columns as the rows of a list show them: what the row is, its details and what stands at its end, then those it does not show. Where none says it stands anywhere, the first is what the row is.
    pub(crate) fn as_list(&self) -> Self {
        let standing = |place: Option<NarrowPlace>| {
            self.columns
                .iter()
                .filter(move |column| column.narrow == place)
        };
        let main = standing(Some(NarrowPlace::Main));
        let details = standing(Some(NarrowPlace::Details));
        let end = standing(Some(NarrowPlace::End));
        let shown = main.chain(details).chain(end);
        let columns = Vec::from_iter(shown.chain(standing(None)).cloned());
        let shown = columns.len() - standing(None).count();
        Self {
            listed: Some(shown.max(columns.len().min(1))),
            columns: columns.into(),
            start: 0,
            end: 0,
        }
    }

    /// Where in the row of a list the column at `at` stands, `None` in a table drawn as columns.
    pub(crate) fn list_place(&self, at: usize) -> Option<ListPlace> {
        let shown = self.listed?;
        Some(match self.columns[at].narrow {
            _ if at >= shown => ListPlace::Unseen,
            Some(NarrowPlace::Main) | None => ListPlace::Main,
            Some(NarrowPlace::Details) => ListPlace::Details,
            Some(NarrowPlace::End) => ListPlace::End,
        })
    }

    /// How many of its columns are drawn, the first ones.
    pub(crate) fn shown(&self) -> usize {
        self.listed.unwrap_or(self.columns.len())
    }

    pub(crate) fn place(&self, column: &C) -> Option<usize> {
        self.columns.iter().position(|shown| shown.key == *column)
    }

    /// The edge the column at `at` is pinned at.
    pub(crate) fn edge(&self, at: usize) -> Option<LineEnd> {
        match at {
            _ if at < self.start => Some(LineEnd::Start),
            _ if at + self.end >= self.columns.len() => Some(LineEnd::End),
            _ => None,
        }
    }

    /// The columns the one at `at` is moved among: those pinned at its edge, or those at neither.
    pub(crate) fn beside(&self, at: usize) -> Range<usize> {
        let count = self.columns.len();
        match self.edge(at) {
            Some(LineEnd::Start) => 0..self.start,
            Some(LineEnd::End) => count - self.end..count,
            None => self.start..count - self.end,
        }
    }
}

/// How many of the columns pinned at each edge are held there, the outermost first: every one, unless they take more than half the view, which is then left by the innermost of the wider side, one after another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    start: usize,
    end: usize,
}

impl Held {
    /// How the columns `arranged`, as wide as `widths` leaves them, are held in the view of `places`.
    pub(crate) fn of<K: RowKey, C: RowKey>(
        arranged: Arranged<K, C>,
        widths: Binding<ColumnWidths<C>>,
        places: RowPlaces,
    ) -> Memo<Self> {
        memo(move || {
            let (mut start, mut end) = arranged.with(|arranged| {
                let count = arranged.columns.len();
                let least = |at: usize| least_width_of(&arranged.columns[at], widths);
                (
                    Vec::from_iter((0..arranged.start).map(least)),
                    Vec::from_iter((count - arranged.end..count).rev().map(least)),
                )
            });
            if !(start.is_empty() && end.is_empty()) && places.is_built() {
                let view = places.viewport().rect().get().width;
                let taken = |side: &[f32]| side.iter().sum::<f32>();
                while view > 0.0 && taken(&start) + taken(&end) > view / 2.0 {
                    match taken(&start) >= taken(&end) {
                        true => start.pop(),
                        false => end.pop(),
                    };
                }
            }
            Self {
                start: start.len(),
                end: end.len(),
            }
        })
    }
}

/// How much of the view is covered at the edge a line is read from and at the one it is read to.
pub(crate) struct Covered {
    pub(crate) start: f32,
    pub(crate) end: f32,
}

/// Where a column pinned is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pin {
    pub(crate) edge: LineEnd,
    /// How far in from that edge of the view.
    pub(crate) inset: f32,
    /// Whether nothing is held outside it.
    pub(crate) outermost: bool,
    /// Whether what scrolls goes under its inner edge.
    pub(crate) innermost: bool,
}

impl Pin {
    /// Where the column at `at` of those `arranged` is held, `None` where it scrolls.
    pub(crate) fn of<K: RowKey, C: RowKey>(
        arranged: &Arrangement<K, C>,
        at: usize,
        held: Held,
        widths: Binding<ColumnWidths<C>>,
    ) -> Option<Self> {
        let edge = arranged.edge(at)?;
        let count = arranged.columns.len();
        let (outside, held, lane) = match edge {
            LineEnd::Start => (0..at, held.start, 0.0),
            LineEnd::End => (at + 1..count, held.end, bar_lane()),
        };
        let rank = outside.len();
        let least = |at: usize| least_width_of(&arranged.columns[at], widths);
        (rank < held).then(|| Self {
            edge,
            inset: lane + outside.map(least).sum::<f32>(),
            outermost: rank == 0,
            innermost: rank + 1 == held,
        })
    }

    /// How far in from `edge` it is held, where it is held at that one.
    pub(crate) fn inset(pin: Option<Self>, edge: LineEnd) -> Option<f32> {
        pin.filter(|pin| pin.edge == edge).map(|pin| pin.inset)
    }
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// The edge a column held as `pin` says draws a line along the inside of, as the innermost there while something scrolls under it, followed.
    pub(crate) fn lined_edge(&self, pin: Option<Pin>) -> Option<LineEnd> {
        let pin = pin.filter(|pin| pin.innermost)?;
        self.scrolls_under(pin.edge).then_some(pin.edge)
    }

    /// Whether something scrolls under the columns held at `edge` now, followed.
    fn scrolls_under(&self, edge: LineEnd) -> bool {
        let viewport = self.places.viewport();
        let past = self.least_width.get() - viewport.rect().get().width;
        let progress = viewport.progress(Axis::Horizontal);
        past >= 1.0
            && match edge {
                LineEnd::Start => progress > 0.0,
                LineEnd::End => progress < 1.0,
            }
    }

    /// Where the column `key` is held, followed.
    pub(crate) fn pin_of(&self, key: &C) -> Option<Pin> {
        let held = |column: &Leased<Column<K, C>>| column.cell.get().pin;
        self.columns
            .with(|columns| columns.iter().find(|column| column.key == *key).map(held))
            .flatten()
    }

    /// How much of the view the columns held at each edge cover, which what is brought into view stops short of, followed.
    pub(crate) fn covered(&self) -> Covered {
        let mut covered = Covered {
            start: 0.0,
            end: 0.0,
        };
        self.columns.with(|columns| {
            for column in columns {
                let cell = column.cell.get();
                match cell.pin {
                    Some(Pin {
                        edge: LineEnd::Start,
                        inset,
                        ..
                    }) => {
                        covered.start = covered.start.max(inset + cell.least_width());
                    }
                    Some(Pin {
                        edge: LineEnd::End,
                        inset,
                        ..
                    }) => {
                        covered.end = covered.end.max(inset + cell.least_width());
                    }
                    None => {}
                }
            }
        });
        covered
    }

    /// The part of the headers in view between the columns held at its edges, as the content they scroll with is laid out.
    pub(crate) fn between_pins(&self) -> Rect {
        let viewport = self.places.viewport();
        let (view, covered) = (viewport.rect().get(), self.covered());
        let (x, y) = viewport.offset();
        let width = view.width - covered.start - covered.end;
        let left = match self.direction.get() {
            Direction::Ltr => covered.start,
            Direction::Rtl => covered.end,
        };
        Rect::new(x.get() + left, y.get(), width.max(0.0), view.height)
    }

    /// Whether the column a header's menu was asked for on can be pinned, followed.
    pub(crate) fn asked_pins(&self) -> bool {
        self.asked_column()
            .is_some_and(|column| column.is_pinnable())
    }

    /// The edge the column a header's menu was asked for on is pinned at, followed.
    pub(crate) fn asked_edge(&self) -> Option<LineEnd> {
        let asked = self.asked_about.get()?;
        self.pins.with(|pins| pins.edge_of(&asked))
    }

    /// Pins the column a header's menu was asked for on at `edge`, or lets it scroll with the others, its header followed into view.
    pub(crate) fn pin_asked(&self, edge: Option<LineEnd>) {
        let Some(column) = self.asked_about.peek() else {
            return;
        };
        let pins = self.pins.peek_with(|pins| pins.with(&column, edge));
        self.pins.set(pins);
        self.say_where(
            &column,
            match edge {
                Some(LineEnd::Start) => strings::COLUMN_PINNED_TO_START,
                Some(LineEnd::End) => strings::COLUMN_PINNED_TO_END,
                None => strings::COLUMN_UNPINNED,
            },
        );
        self.header_drag.get().seek(column);
    }
}
