//! A [`table`](crate::table) drawn as a list on a narrow surface: when it is, which of its columns stand where in each row, and how its rows stand then.

use std::rc::Rc;

use telar::__markup::Leased;
use telar::focus::{self, FocusId};
use telar::{
    Memo, NodeId, Reactive, RwSignal, SortDirection, after_settle, effect, layout_grid, memo,
    signal, untrack,
};

use crate::collections::table::column_order::Arranged;
use crate::collections::table::content::{CellProps, Declared, DeclaredCell, TableLine};
use crate::collections::table::table_state::{Column, Columns, Table, sort_words};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey, Stance};
use crate::shared::{self, Mark};
use crate::strings;

/// The mark of rows sorted in `direction`, beside the name of what they are sorted by.
pub(crate) fn arrow_of(direction: SortDirection) -> Mark {
    match direction {
        SortDirection::Ascending => Mark::ArrowUp,
        SortDirection::Descending => Mark::ArrowDown,
    }
}

/// How large the box is of what a list says and does not draw: the least one a reader finds.
pub(crate) const UNSEEN: f32 = 1.0;

/// How much taller than a row on one line one that says its details under what it is stands.
const TWO_LINES: f32 = 4.0 / 3.0;

/// Where in the row of a list a column stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListPlace {
    Main,
    Details,
    End,
    /// Nowhere: its cells are heard and not drawn.
    Unseen,
}

/// The columns of a table drawn as a list by where they stand in its rows, none in one drawn as columns.
pub(crate) struct ListColumns<K: RowKey, C: RowKey> {
    /// What the row is, one column.
    pub(crate) main: Columns<K, C>,
    pub(crate) details: Columns<K, C>,
    pub(crate) end: Columns<K, C>,
    pub(crate) unseen: Columns<K, C>,
}

impl<K: RowKey, C: RowKey> Clone for ListColumns<K, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey, C: RowKey> Copy for ListColumns<K, C> {}

impl<K: RowKey, C: RowKey> ListColumns<K, C> {
    /// Those of `every` column, in the order `arranged`.
    pub(crate) fn of(every: Columns<K, C>, arranged: Arranged<K, C>) -> Self {
        let standing = |place: ListPlace| {
            memo(move || {
                every.with(|every| {
                    arranged.with(|arranged| {
                        let stands = |column: &&Leased<Column<K, C>>| {
                            let at = arranged.place(&column.key);
                            at.and_then(|at| arranged.list_place(at)) == Some(place)
                        };
                        every.iter().filter(stands).cloned().collect()
                    })
                })
            })
        };
        Self {
            main: standing(ListPlace::Main),
            details: standing(ListPlace::Details),
            end: standing(ListPlace::End),
            unseen: standing(ListPlace::Unseen),
        }
    }
}

/// Whether the table `listed` is drawn as a list now: on a narrow surface, where a column says where it stands there or a row draws itself.
pub(crate) fn drawn_as_list<K: RowKey, C: RowKey>(listed: Memo<Declared<K, C>>) -> Memo<bool> {
    let asks = memo(move || {
        listed.with(|listed| {
            listed.columns.iter().any(|column| column.narrow.is_some())
                || listed.rows.iter().any(|row| row.drawn_narrow().is_some())
        })
    });
    memo(move || asks.get() && shared::surface_is_narrow())
}

/// Keeps the keyboard in `table`, which stands in `host`, as it comes to be drawn the other way, where that takes away the control that held it: on what then orders the rows, or on the rows themselves.
pub(crate) fn keep_the_keyboard<K: RowKey, C: RowKey>(
    table: Table<K, C>,
    host: RwSignal<Option<NodeId>>,
) {
    let held: RwSignal<Option<(FocusId, bool)>> = signal(None);
    effect(move || {
        let (as_list, now) = (table.as_list.get(), focus::current());
        let Some(host) = host.peek() else {
            return;
        };
        match (now, held.peek()) {
            (Some(now), Some((before, _))) if now == before => {}
            (Some(now), _) => {
                let on_rows = table
                    .grid
                    .is_some_and(|grid| untrack(|| grid.holds_focus()));
                let here = !on_rows && untrack(|| focus::holds_focus_within(host));
                held.set(here.then_some((now, as_list)));
            }
            (None, Some((before, form))) => {
                held.set(None);
                if form != as_list && focus::node_of(before).is_none() {
                    // What takes its place may not be built yet.
                    after_settle(move || {
                        if untrack(focus::current).is_none() {
                            focus::pass_to_first_in(host);
                        }
                    });
                }
            }
            (None, None) => {}
        }
    });
}

/// The heights a cell of a table is laid out at.
#[derive(Clone, Copy)]
pub(crate) struct CellHeights {
    pub(crate) height: Option<f32>,
    pub(crate) min_height: Option<f32>,
    pub(crate) pad_y: f32,
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// How tall a row of the list stands at least, where its columns say what stands where.
    pub(crate) fn list_row_height(&self) -> f32 {
        let details = untrack(|| self.list.details.with(|columns| !columns.is_empty()));
        match details {
            true => layout_grid().snap_size_y((self.row_height * TWO_LINES).round()),
            false => self.row_height,
        }
    }

    /// Stands the rows as the table is drawn now, as a list or as columns, for its loop of rows to be built again so.
    pub(crate) fn stand_rows(&self) {
        let (wraps, measured) = (self.wraps.peek(), self.details.peek());
        let as_list = self.as_list.peek();
        let row_height = match as_list {
            true => self.list_row_height(),
            false => self.row_height,
        };
        let stance = Stance {
            row_height,
            header: if as_list { 0.0 } else { row_height },
            footer: if self.sums_up { row_height } else { 0.0 },
            measured: as_list || wraps || measured,
            wraps: as_list || wraps,
        };
        if as_list {
            self.leave_the_header();
        }
        let held = self.grid.filter(|grid| grid.holds_focus());
        let held = held.and_then(|grid| untrack(|| grid.cursor_index()));
        self.places.stand(stance, held);
    }

    /// Takes the cursor of a grid off the header, which a list does not draw, to the row at the top of the view.
    fn leave_the_header(&self) {
        let Some(grid) = self.grid else {
            return;
        };
        let Some(cursor) = grid.cursor().filter(|cursor| cursor.row == Line::Head) else {
            return;
        };
        let rows = untrack(|| grid.entries());
        if let Some(top) = self.places.in_view_at(0.0, rows.len()) {
            grid.put_cursor(&GridCell {
                row: Line::Entry(rows[top].id.clone()),
                column: cursor.column,
            });
        }
    }

    /// The heights its cells are laid out at: in a list what each draws, clear of the cursor's ring, the row giving them room.
    pub(crate) fn cell_heights(&self) -> CellHeights {
        match self.as_list.peek() {
            true => CellHeights {
                height: None,
                min_height: None,
                pad_y: match self.is_placed() {
                    true => shared::gap_xs(self.size()),
                    false => 0.0,
                },
            },
            false => CellHeights {
                height: self.places.height(),
                min_height: self.places.min_height(),
                pad_y: self.places.pad_y(),
            },
        }
    }

    /// How far the words of a cell a list draws are from its edges: none in a table whose rows draw themselves, from edge to edge.
    pub(crate) fn list_ring(&self) -> f32 {
        match self.is_placed() {
            true => shared::gap_sm(self.size()),
            false => 0.0,
        }
    }

    /// Whether its columns say where they stand in a list.
    fn is_placed(&self) -> bool {
        untrack(|| {
            self.listed
                .with(|listed| listed.columns.iter().any(|column| column.narrow.is_some()))
        })
    }

    /// How tall the mark that opens a row is pressed.
    pub(crate) fn mark_height(&self) -> f32 {
        match self.as_list.peek() {
            true => shared::least_height(self.size()),
            false => self.places.line_height(),
        }
    }

    /// The cell of `row` in `column` as a list shows it, followed: what draws the row, for one that draws itself, in the first.
    pub(crate) fn listed_cell(
        &self,
        row: &Rc<TableLine<K, C>>,
        column: &C,
    ) -> Reactive<Option<DeclaredCell<C>>> {
        let drawn = row
            .drawn_narrow()
            .filter(|_| untrack(|| self.leads(column)));
        let Some(drawn) = drawn.cloned() else {
            return row.shown_in(column);
        };
        let (row, named) = (Rc::clone(row), column.clone());
        let said = Reactive::of(move || {
            let cell = row.cell(&named);
            cell.map_or_else(String::new, |cell| cell.text.get())
        });
        let props = CellProps::props().column(column.clone()).text(said);
        Reactive::constant(Some(DeclaredCell::made(props.children(drawn).build())))
    }

    /// The first column the rows are sorted by of those there are, and which way, followed.
    pub(crate) fn first_sort(&self) -> Option<(String, SortDirection)> {
        let sort = self.sort.get();
        self.every.with(|every| {
            sort.iter().find_map(|sort| {
                let column = every.iter().find(|column| column.key == sort.column)?;
                Some((column.label(), sort.direction))
            })
        })
    }

    /// Whether the button that orders the rows stands over them: in a list, which draws no header to sort or group them from, where a column does either.
    pub(crate) fn is_ordered_from_over_it(&self) -> bool {
        let orders = |column: &Leased<Column<K, C>>| column.is_sortable() || column.is_groupable();
        self.as_list.get() && self.every.with(|every| every.iter().any(orders))
    }

    /// What the button over a list says the rows are ordered by: the first column they are sorted by, or what it does while they are not.
    pub(crate) fn order_words(&self) -> String {
        let sorts = self
            .every
            .with(|every| every.iter().any(|column| column.is_sortable()));
        match self.first_sort() {
            Some((label, _)) => strings::text_with(strings::SORT_BY, &[("label", &label)]),
            None if sorts => strings::text(strings::SORT),
            None => strings::text(strings::GROUP),
        }
    }

    /// All the rows are sorted by, in words, followed.
    pub(crate) fn sorted_words(&self) -> String {
        let sort = self.sort.get();
        self.every.get();
        sort_words(self.every, &sort)
    }
}
