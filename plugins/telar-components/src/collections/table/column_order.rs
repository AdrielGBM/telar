//! The order the columns of a [`table`](crate::table) stand in: as they are declared until the person or the application puts them in another, and what moving one, dragged by its header or from its menu, does to it.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use telar::__markup::Leased;
use telar::{
    AreaLayout, Axis, Binding, CarriedItem, DragItem, DragSession, DropArea, DropAreaId, DropPlace,
    Memo, NodeId, ReadSignal, Rect, RwSignal, apply_move, layout_signal, memo, on_cleanup, signal,
    untrack,
};

use crate::collections::table::column_pins::{Arrangement, ColumnPins};
use crate::collections::table::content::{Declared, ListedColumn};
use crate::collections::table::table_state::{Column, Table};
use crate::shared::rows::RowKey;
use crate::strings;

/// The columns of a table in the order they stand in.
pub(crate) type Arranged<K, C> = Memo<Arrangement<K, C>>;

pub(crate) type ListedColumns<K, C> = Rc<[Rc<ListedColumn<K, C>>]>;

/// The columns of `listed` in `order`, those it leaves out after them as they are declared, and those `pins` names at the edge it holds them at, or the very columns listed while neither names any; as a list shows them where `as_list` says so.
pub(crate) fn arranged<K: RowKey, C: RowKey>(
    listed: Memo<Declared<K, C>>,
    order: Binding<Vec<C>>,
    pins: Binding<ColumnPins<C>>,
    as_list: Memo<bool>,
) -> Arranged<K, C> {
    memo(move || {
        let columns = listed.with(|listed| Rc::clone(&listed.columns));
        let columns = order.with(|order| arrange(columns, order));
        let columns = pins.with(|pins| Arrangement::of(columns, pins));
        match as_list.get() {
            true => columns.as_list(),
            false => columns,
        }
    })
}

fn arrange<K: RowKey, C: RowKey>(columns: ListedColumns<K, C>, order: &[C]) -> ListedColumns<K, C> {
    if order.is_empty() {
        return columns;
    }
    let full = in_full(order, columns.iter().map(|column| &column.key));
    let shown = |key: &C| columns.iter().find(|column| column.key == *key);
    full.iter().filter_map(shown).cloned().collect()
}

/// `order` with each key once and, after them, those of `declared` it leaves out.
fn in_full<'a, C: RowKey>(order: &'a [C], declared: impl Iterator<Item = &'a C>) -> Vec<C> {
    let mut seen = HashSet::new();
    let keys = order.iter().chain(declared);
    keys.filter(|key| seen.insert(*key)).cloned().collect()
}

/// The order `full` becomes once `column` stands in the gap `to` among those of `beside`, which are in that order: next to the one it then follows, or before the first, so the columns not shown keep their places. `None` where it stands there already.
fn moved<C: RowKey>(mut full: Vec<C>, beside: &[C], column: &C, to: usize) -> Option<Vec<C>> {
    let place = |keys: &[C], key: &C| keys.iter().position(|at| at == key);
    let mut placed = beside.to_vec();
    if !apply_move(&mut placed, place(beside, column)?, to) {
        return None;
    }
    let at = place(&placed, column)?;
    full.retain(|key| key != column);
    let to = match at.checked_sub(1) {
        Some(before) => place(&full, &placed[before])? + 1,
        None => place(&full, placed.get(1)?)?,
    };
    full.insert(to, column.clone());
    Some(full)
}

/// Which side of the column it stands beside another is moved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MoveWay {
    Before,
    After,
}

/// An end of the line the columns stand in, or of one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineEnd {
    Start,
    End,
}

/// What the headers of a table that can be dragged share: what the pointer carries, and where each header is.
pub(crate) struct HeaderDrag<C: RowKey> {
    pub(crate) session: DragSession<C>,
    area: RwSignal<Option<DropAreaId>>,
    /// The row the headers are in, as laid out.
    row: Cell<Option<ReadSignal<Rect>>>,
    headers: RefCell<HashMap<C, RwSignal<Rect>>>,
    /// The column moved from its menu, whose header is brought into view once it is laid out where it went.
    sought: RefCell<Option<C>>,
}

impl<C: RowKey> HeaderDrag<C> {
    pub(crate) fn new() -> Rc<Self> {
        Rc::new(Self {
            session: DragSession::new(),
            area: signal(None),
            row: Cell::new(None),
            headers: RefCell::default(),
            sought: RefCell::new(None),
        })
    }

    /// Records `laid` as where the header of `column` is, until it is dropped. Call it while the header is built, so the withdrawal belongs to it.
    pub(crate) fn track(self: &Rc<Self>, column: &C, laid: RwSignal<Rect>) {
        self.headers.borrow_mut().insert(column.clone(), laid);
        let (headers, column) = (Rc::downgrade(self), column.clone());
        on_cleanup(move || {
            let Some(headers) = headers.upgrade() else {
                return;
            };
            let mut headers = headers.headers.borrow_mut();
            // A header built again under the same key is recorded before the old one goes.
            if headers.get(&column) == Some(&laid) {
                headers.remove(&column);
            }
        });
    }

    fn laid(&self, column: &C) -> Rect {
        let headers = self.headers.borrow();
        headers.get(column).map(RwSignal::get).unwrap_or_default()
    }

    /// Brings the header of `column` into view once it is laid out where it went.
    pub(crate) fn seek(&self, column: C) {
        self.sought.replace(Some(column));
    }

    /// Whether `column` is the one moved from its menu and not seen since, forgetting it.
    pub(crate) fn takes_sight_of(&self, column: &C) -> bool {
        let mut sought = self.sought.borrow_mut();
        sought.take_if(|sought| sought == column).is_some()
    }
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// The columns as the last write leaves them, which those shown follow only once what wrote it is done.
    fn arranged_now(&self) -> Arrangement<K, C> {
        let columns = arrange(self.listed.peek().columns, &self.order.peek());
        self.pins.peek_with(|pins| Arrangement::of(columns, pins))
    }

    /// Whether any of its columns can be moved.
    pub(crate) fn moves_columns(&self) -> bool {
        let movable = |column: &Leased<Column<K, C>>| column.is_movable();
        !self.as_list.get() && self.columns.with(|columns| columns.iter().any(movable))
    }

    /// Moves `column` to the gap `to` among the columns, telling a reader where it then stands; `false`, and nothing, where it stands beside that gap, or those it stands among end short of it: a pinned column moves among those pinned at its edge.
    fn move_column(&self, column: &C, to: usize) -> bool {
        let now = self.arranged_now();
        let Some(at) = now.place(column) else {
            return false;
        };
        let among = now.beside(at);
        if !(among.start..=among.end).contains(&to) {
            return false;
        }
        let beside = now.columns[among.clone()].iter();
        let beside = Vec::from_iter(beside.map(|column| column.key.clone()));
        let move_in = |full| moved(full, &beside, column, to - among.start);
        match now.edge(at) {
            Some(edge) => {
                let mut pins = self.pins.peek();
                let side = pins.at_mut(edge);
                let Some(order) = move_in(side.clone()) else {
                    return false;
                };
                *side = order;
                self.pins.set(pins);
            }
            None => {
                let listed = self.listed.peek();
                let declared = listed.columns.iter().map(|column| &column.key);
                let Some(order) = move_in(in_full(&self.order.peek(), declared)) else {
                    return false;
                };
                self.order.set(order);
            }
        }
        self.say_where(column, strings::COLUMN_MOVED);
        true
    }

    /// Tells a reader, as `words` put it, where `column` stands now: the header keeps the cursor wherever it goes, so nothing else says it.
    pub(crate) fn say_where(&self, column: &C, words: &str) {
        let now = self.arranged_now();
        let Some(at) = now.place(column) else {
            return;
        };
        let label = untrack(|| now.columns[at].label.get());
        let (position, count) = ((at + 1).to_string(), now.columns.len().to_string());
        let words = strings::text_with(
            words,
            &[
                ("label", &label),
                ("position", &position),
                ("count", &count),
            ],
        );
        self.said.update(|said| said.say(words));
    }

    /// The gap next to the one `column` stands in, the `way` asked for, `None` at that end of those it is moved among, followed.
    fn gap_beside(&self, column: &C, way: MoveWay) -> Option<usize> {
        self.arranged.with(|arranged| {
            let at = arranged.place(column)?;
            let among = arranged.beside(at);
            match way {
                MoveWay::Before => (at > among.start).then(|| at - 1),
                MoveWay::After => (at + 1 < among.end).then_some(at + 2),
            }
        })
    }

    /// Whether the column a header's menu was asked for on can be moved, followed.
    pub(crate) fn asked_moves(&self) -> bool {
        self.asked_column()
            .is_some_and(|column| column.is_movable())
    }

    /// Whether the column a header's menu was asked for on has one to move past the `way` asked for, followed.
    pub(crate) fn can_move_asked(&self, way: MoveWay) -> bool {
        let asked = self.asked_about.get();
        asked.is_some_and(|column| self.gap_beside(&column, way).is_some())
    }

    /// Moves the column a header's menu was asked for on past the one beside it, its header followed into view.
    pub(crate) fn move_asked(&self, way: MoveWay) {
        let Some(column) = self.asked_about.peek() else {
            return;
        };
        let gap = untrack(|| self.gap_beside(&column, way));
        if gap.is_some_and(|to| self.move_column(&column, to)) {
            self.header_drag.get().seek(column);
        }
    }

    /// `column` as its header is dragged, `None` where it stays.
    pub(crate) fn carried(&self, column: &Leased<Column<K, C>>) -> Option<CarriedItem> {
        if !untrack(|| column.is_movable()) {
            return None;
        }
        let (key, named) = (column.key.clone(), column.clone());
        let (drag, table) = (self.header_drag.get(), *self);
        let item = DragItem::new(move || Some(key.clone()))
            .label(move || named.label())
            .along(Axis::Horizontal)
            .within(move || table.headers_in_view());
        Some(CarriedItem::new(drag.session.clone(), item))
    }

    /// The part of the headers in view, as the content they scroll with is laid out.
    fn headers_in_view(&self) -> Rect {
        let row = self.header_drag.get().row.get();
        let viewport = self.places.viewport();
        let (x, y) = viewport.peek_offset();
        let view = viewport.rect().peek();
        // A point on the very edge of a view rounds to either side of it, and nothing is dropped outside.
        let inside = Rect::new(x + 1.0, y, view.width - 2.0, view.height);
        row.and_then(|row| row.peek().intersect(inside))
            .unwrap_or_default()
    }

    /// Where the pointer finds each header, in order: those that scroll only where no pinned one covers them.
    fn headers_reached(&self) -> Vec<Rect> {
        let (drag, between) = (self.header_drag.get(), self.between_pins());
        let (left, right) = (between.x, between.x + between.width);
        self.columns.with(|columns| {
            let reached = columns.iter().map(|column| {
                let laid = drag.laid(&column.key);
                if column.cell.get().pin.is_some() {
                    return laid;
                }
                let (from, to) = (
                    laid.x.clamp(left, right),
                    (laid.x + laid.width).clamp(left, right),
                );
                Rect::new(from, laid.y, to - from, laid.height)
            });
            reached.collect()
        })
    }

    /// Registers `header`, the row the headers are in, as where a column dragged lands between two others.
    pub(crate) fn takes_columns(&self, header: NodeId) {
        let Some(bounds) = layout_signal(header) else {
            return;
        };
        let (table, drag) = (*self, self.header_drag.get());
        drag.row.set(Some(bounds));
        let layout = move |bounds: ReadSignal<Rect>| AreaLayout {
            bounds: bounds.get(),
            items: table.headers_reached(),
        };
        let area = DropArea::new(
            header,
            Axis::Horizontal,
            move |column: &C, place| table.takes(column, place),
            move |column: C, place| {
                table.move_column(&column, *place.at());
            },
        );
        let area = drag.session.area(area.layout(move || layout(bounds)));
        drag.area.set(Some(area));
    }

    /// Whether `column` would move by landing at `place`.
    fn takes(&self, column: &C, place: DropPlace<usize>) -> bool {
        let now = self.arranged_now();
        match (place, now.place(column)) {
            (DropPlace::Between(gap), Some(at)) => {
                let among = now.beside(at);
                (among.start..=among.end).contains(&gap) && gap != at && gap != at + 1
            }
            _ => false,
        }
    }

    /// Which edge of the header of `column` the column dragged would land on, followed: the start of the one it would stand before, or the end of the last it is moved among.
    pub(crate) fn lands_on(&self, column: &C) -> Option<LineEnd> {
        let drag = self.header_drag.get();
        let DropPlace::Between(gap) = drag.session.place_in(drag.area.get()?)? else {
            return None;
        };
        let carried = drag.session.carried()?;
        self.arranged.with(|arranged| {
            let at = arranged.place(column)?;
            let among = arranged.beside(arranged.place(&carried)?);
            match gap {
                _ if gap == at + 1 && gap == among.end => Some(LineEnd::End),
                _ if gap == at && gap < among.end => Some(LineEnd::Start),
                _ => None,
            }
        })
    }
}
