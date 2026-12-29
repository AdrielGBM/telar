//! What a [`table`](crate::table) is built from and keeps: its columns, its rows in the order they are sorted, and what the keyboard, the pointer and a reader do with them.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Align, Color, ConsumedKeys, Direction, FocusRing, Handler, JustifyContent, Key, KeyNav,
    KeyNavMove, Memo, NamedKey, OwnerCell, PressedBy, Reactive, Rect, ScrollbarStyle,
    SortDirection, Sought, Tone,
    focus::{self, SetPosition},
    layout_signal, memo,
};

use crate::collections::rows_handle::RowsHandle;
use crate::collections::table::content::{ColumnDecl, ColumnWidth, TableLine};
use crate::layout::resizable::resize_handle::ResizableTokens;
use crate::shared;
use crate::shared::collection::{Collection, CollectionState, GridCell};
use crate::shared::row_cells::corner_keys;
use crate::shared::rows::{Line, RowKey, RowPlaces, RowState, row_fill};
use crate::shared::selection::{Gesture, Selection, every_key};
use telar::{Binding, ControlSize};

/// A table's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the table is built or painted, so a table's rows stand at the height every other list's do.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TableTokens {
    /// Height of a row, the header's included, at the regular size and scaled with the table's own. `None` is [`metrics::row_height`](crate::metrics::row_height).
    pub row_height: Option<f32>,
    /// Space between a cell's edges and what it shows, likewise. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
    /// Corner of a row's wash and of the keyboard's cursor. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
}

impl TableTokens {
    /// The height of a row of a table of `size`, in whole pixels: a virtual list places the rows it has not built by multiplying it, and a fractional height drifts off the pixels layout snaps the built ones to.
    pub fn row_height(&self, size: ControlSize) -> f32 {
        crate::collections::list::item::scaled_row_height(self.row_height, size)
    }
}

/// The widths the user gave the columns resized from their headers, in logical px by column id: what [`TableProps::widths`](crate::TableProps::widths) binds, and what an application keeps to give the table its layout back.
pub type ColumnWidths = BTreeMap<Arc<str>, f32>;

/// Which column the rows are sorted by, and which way.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableSort {
    /// The id of the column sorted by.
    pub column: Arc<str>,
    /// Which way: ascending, or descending.
    pub direction: SortDirection,
}

/// What a column is laid out and operated by, apart from its label: the table is built again when it changes.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ColumnShape {
    id: Arc<str>,
    width: (bool, u32),
    align: u8,
    sortable: bool,
    resizable: bool,
    min_width: u32,
    wrap: bool,
}

impl ColumnShape {
    pub(crate) fn of(column: &ColumnDecl) -> Self {
        Self {
            id: column.id.clone(),
            width: match column.width {
                ColumnWidth::Fixed(width) => (true, width.to_bits()),
                ColumnWidth::Flex(share) => (false, share.to_bits()),
            },
            align: column.align as u8,
            sortable: column.sortable,
            resizable: column.resizable,
            min_width: column.min_width.to_bits(),
            wrap: column.wrap,
        }
    }
}

/// What makes a table a grid: the rows its caller chooses, and what it does with one acted on.
pub(crate) struct Walked<K: RowKey> {
    pub(crate) selection: Selection<K>,
    pub(crate) on_activate: Option<Handler<fn(K)>>,
}

impl<K: RowKey> Clone for Walked<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for Walked<K> {}

/// What a table keeps between its builds: everything its props say, apart from what it holds and what it shows while it has none.
pub(crate) struct Setup<K: RowKey> {
    pub(crate) size: ControlSize,
    pub(crate) sort: Binding<Option<TableSort>>,
    pub(crate) on_sort_change: Option<Handler<fn(TableSort)>>,
    pub(crate) sort_rows: bool,
    pub(crate) widths: Binding<ColumnWidths>,
    pub(crate) grid: Option<Walked<K>>,
    pub(crate) handle: Option<RowsHandle<K>>,
    pub(crate) label: Reactive<String>,
}

impl<K: RowKey> Clone for Setup<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for Setup<K> {}

/// What a table's grid keeps on top of its role's keys: Home and End with Ctrl or Command, Shift or not, for the first and the last cell, and in a table choosing several rows A with the primary modifier alone held, which chooses every one.
pub(crate) fn grid_keys(multiple: bool) -> ConsumedKeys {
    corner_keys() | every_key(multiple)
}

/// The row on `line` of a table of `rows` rows under its header, as the table counts its lines: the header first.
pub(crate) fn line_place(line: usize, rows: usize) -> SetPosition {
    SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN.saturating_add(line as u32),
        size: NonZeroU32::MIN.saturating_add(rows as u32),
    }
}

/// The space a row keeps at its start and its end.
#[derive(Clone, Copy)]
pub(crate) struct BarLane {
    pub(crate) start: f32,
    pub(crate) end: f32,
}

/// How a cell is laid out in its column, in the header or in a row: its width, where its content sits across it, and the space from its edges.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct CellBox {
    pub(crate) justify: JustifyContent,
    pub(crate) pad_start: f32,
    pub(crate) pad_end: f32,
    pub(crate) width: Option<f32>,
    pub(crate) basis: Option<f32>,
    pub(crate) grow: f32,
    pub(crate) shrink: f32,
    pub(crate) min_width: f32,
}

impl CellBox {
    /// A cell of `column` in a table of `size`: at the width it was `resized` to, never under its narrowest, else at its own.
    ///
    /// The rule between two columns is drawn half a handle's thickness inside the first, so a column's padding is measured from that rule rather than from where the boxes meet, and what it shows stands as far from the rule on either side, `before` and `after` it, where there is one.
    fn of(
        column: &ColumnDecl,
        resized: Option<f32>,
        before: bool,
        after: bool,
        size: ControlSize,
    ) -> Self {
        let pad = TableTokens::current().pad_x(size);
        let rule_off = ResizableTokens::current().thickness() / 2.0;
        let width = match resized {
            Some(width) => ColumnWidth::Fixed(width.max(column.min_width)),
            None => column.width,
        };
        let (width, basis, grow, shrink, min_width) = match width {
            ColumnWidth::Fixed(width) => (Some(width), None, 0.0, 0.0, 0.0),
            ColumnWidth::Flex(share) => (None, Some(0.0), share, 1.0, column.min_width),
        };
        Self {
            justify: match column.align {
                Align::Start => JustifyContent::START,
                Align::Center => JustifyContent::CENTER,
                Align::End => JustifyContent::END,
            },
            pad_start: pad - if before { rule_off } else { 0.0 },
            pad_end: pad + if after { rule_off } else { 0.0 },
            width,
            basis,
            grow,
            shrink,
            min_width,
        }
    }
}

type Grid<K> = CollectionState<Rc<TableLine<K>>, GridCell<K>>;

/// A table as its rows, its header and its keys use it.
pub(crate) struct Table<K: RowKey> {
    pub(crate) columns: OwnerCell<Rc<[Rc<ColumnDecl>]>>,
    /// How a cell of each column is laid out now.
    pub(crate) cells: Memo<Vec<CellBox>>,
    /// What each column is called now, as the markup declares it: `columns` keeps the declarations the table was built from, whose labels go with the run of the markup that wrote them.
    pub(crate) labels: Memo<Vec<String>>,
    pub(crate) rows: Memo<Collection<Rc<TableLine<K>>>>,
    pub(crate) places: RowPlaces,
    /// The cursor, the selection and activation of a table its caller made a grid.
    pub(crate) grid: Option<Grid<K>>,
    pub(crate) sort: Binding<Option<TableSort>>,
    pub(crate) on_sort_change: Option<Handler<fn(TableSort)>>,
    pub(crate) widths: Binding<ColumnWidths>,
    /// The header's height, and the least a row stands at.
    pub(crate) row_height: f32,
    /// The way the table is read, which side of its rows is their end.
    pub(crate) direction: Memo<Direction>,
}

impl<K: RowKey> Clone for Table<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for Table<K> {}

impl<K: RowKey> Table<K> {
    pub(crate) fn grid(&self) -> Grid<K> {
        self.grid.expect("only a grid is walked by a cursor")
    }

    /// The row the keys act on while the cursor rests on no row listed, subscribing the caller: the row the grid's state acts from, else the first. Kept built, so Enter always reaches it.
    fn acting_row(&self, rows: &Collection<Rc<TableLine<K>>>) -> Option<usize> {
        self.grid().at(rows).or_else(|| rows.first())
    }

    pub(crate) fn width(&self) -> usize {
        self.columns.with(|columns| columns.len())
    }

    pub(crate) fn column(&self, index: usize) -> Rc<ColumnDecl> {
        self.columns.with(|columns| Rc::clone(&columns[index]))
    }

    /// What the column at `index` is called, read as it changes.
    pub(crate) fn label_of(&self, index: usize) -> impl Fn() -> String + Copy + 'static {
        let labels = self.labels;
        move || labels.with(|labels| labels.get(index).cloned().unwrap_or_default())
    }

    pub(crate) fn size(&self) -> ControlSize {
        self.places.size()
    }

    /// How a cell in the column at `index` is laid out now.
    pub(crate) fn cell(&self, index: usize) -> CellBox {
        self.cells.with(|cells| cells[index])
    }

    /// How a cell of each of `columns` is laid out in a table of `size` at the `widths` its columns were resized to.
    pub(crate) fn cells_of(
        columns: OwnerCell<Rc<[Rc<ColumnDecl>]>>,
        widths: Binding<ColumnWidths>,
        size: ControlSize,
    ) -> Memo<Vec<CellBox>> {
        memo(move || {
            let columns = columns.get();
            let places = columns.iter().enumerate();
            widths.with(|widths| {
                places
                    .map(|(index, column)| {
                        let resized = widths.get(&column.id).copied();
                        CellBox::of(column, resized, index > 0, index + 1 < columns.len(), size)
                    })
                    .collect()
            })
        })
    }

    /// The space a row's cells stop short of its edges by, clear of the lane the scroll draws its vertical bar in, on the right in either direction, so the bar never covers the last column or takes the press meant for its splitter, and the row's wash still runs under it.
    pub(crate) fn bar_lane(&self) -> BarLane {
        let width = ScrollbarStyle::default().width;
        match self.direction.get() {
            Direction::Ltr => BarLane {
                start: 0.0,
                end: width,
            },
            Direction::Rtl => BarLane {
                start: width,
                end: 0.0,
            },
        }
    }

    /// The keys of the rows built wherever the view is: in a grid that of the row the keys act on, and in a table, whose reader walks only the rows that exist, every one.
    pub(crate) fn kept_rows(&self) -> Vec<(K, usize)> {
        self.rows.with(|rows| match self.grid {
            Some(_) => {
                let acting = self.acting_row(rows).map(|at| rows[at].built_under());
                Vec::from_iter(acting)
            }
            None => rows.iter().map(|row| row.built_under()).collect(),
        })
    }

    /// The row the application keyed `key`, by what it is built under now.
    pub(crate) fn sought(&self, key: &K) -> Sought<(K, usize)> {
        self.rows.with(|rows| match rows.position(key) {
            Some(at) => Sought::Row(rows[at].built_under()),
            None => Sought::Gone,
        })
    }

    /// What the row `id` of a grid is washed with, at the theme's strengths: the selection's wash while it is chosen, else the pointer's while `hovered`.
    pub(crate) fn wash(&self, id: &K, hovered: bool) -> Option<Color> {
        row_fill(
            &Reactive::default_to(|| Tone::Ink),
            RowState {
                selected: self.grid().selection().is_selected(id),
                hovered,
            },
        )
    }

    /// The keyboard's ring on the cell `at` of a grid while the cursor rests there.
    pub(crate) fn ring(&self, at: &GridCell<K>) -> Option<FocusRing> {
        self.grid().shows_cursor(at).then(shared::focus_ring)
    }

    /// Where the row `id` stands among the rows as they are ordered now, its header counted first: worked out again as the rows change, and heard by the row only where it moved or their number changed. A row no longer among them stays where it last stood.
    pub(crate) fn place_of(&self, id: K) -> Memo<SetPosition> {
        let rows = self.rows;
        let last = Cell::new(line_place(0, 0));
        memo(move || {
            rows.with(|rows| {
                if let Some(at) = rows.position(&id) {
                    last.set(line_place(at + 1, rows.len()));
                }
            });
            last.get()
        })
    }

    pub(crate) fn sorted_by(&self, column: &str) -> Option<SortDirection> {
        self.sort.with(|sort| {
            sort.as_ref()
                .filter(|sort| &*sort.column == column)
                .map(|sort| sort.direction)
        })
    }

    /// Scrolls the least distance across that brings the cell `at` into view, once it is built; its row's place brings it into view down.
    fn reveal_across(&self, at: &GridCell<K>) {
        let viewport = self.places.viewport();
        if viewport.rect().peek().height <= 0.0 {
            return;
        }
        let Some(cell) = self
            .grid()
            .built()
            .get(at)
            .and_then(focus::node_of)
            .and_then(layout_signal)
        else {
            return;
        };
        let cell = cell.peek();
        let (_, y) = viewport.peek_offset();
        viewport.reveal_rect(Rect::new(cell.x, y, cell.width, 0.0), 0.0);
    }

    /// Puts the cursor on the cell `at` and the keyboard on the grid, as a reader moving to that cell asks.
    pub(crate) fn reach(&self, at: &GridCell<K>) {
        self.grid().reach(at);
        self.reveal_across(at);
    }

    /// Sorts the rows by `column`, ascending the first time and the other way each time after.
    pub(crate) fn sort_by(&self, column: usize) {
        let Some(column) = self
            .columns
            .get()
            .get(column)
            .filter(|column| column.sortable)
            .cloned()
        else {
            return;
        };
        let direction = self
            .sorted_by(&column.id)
            .map_or(SortDirection::Ascending, SortDirection::reversed);
        let sort = TableSort {
            column: column.id.clone(),
            direction,
        };
        self.sort.set(Some(sort.clone()));
        if let Some(on_sort_change) = self.on_sort_change {
            on_sort_change.run(sort);
        }
    }

    /// What a press on the cell `at` of a grid does: sorts by its column on the header, and anywhere else chooses its row as the modifiers held say, activating it on a double press.
    pub(crate) fn press(&self, at: &GridCell<K>, by: PressedBy) {
        let grid = self.grid();
        if at.row == Line::Head {
            grid.put_cursor(at);
            self.sort_by(at.column);
        }
        grid.press(at, by, |rows, index, gesture| {
            let chosen = grid.choose(rows, index, gesture);
            grid.put_cursor(at);
            chosen
        });
    }

    pub(crate) fn on_key(&self, key: &Key, direction: Direction) -> bool {
        let width = self.width();
        if width == 0 {
            return false;
        }
        let grid = self.grid();
        let rows = grid.entries();
        let acting = self.acting_row(&rows).map_or(Line::Head, Line::Entry);
        let (line, column) = grid
            .cursor()
            .and_then(|at| Some((rows.line_of(&at)?, at.column)))
            .unwrap_or((acting, 0));
        let modifiers = telar::modifiers();
        let multiple = grid.selection().is_multiple();
        let corner = !modifiers.is_alt && (modifiers.is_ctrl || modifiers.is_meta);
        let plain = modifiers.is_plain();
        let (to, column) = match (key, line) {
            (Key::Char('a' | 'A'), _)
                if multiple && modifiers == telar::keyboard_convention().primary() =>
            {
                grid.choose_all(&rows);
                return true;
            }
            (Key::Named(NamedKey::Enter | NamedKey::Space), Line::Head) => {
                self.sort_by(column);
                return true;
            }
            (Key::Named(NamedKey::Space), Line::Entry(index)) => {
                let gesture = match multiple {
                    true => Gesture::of_space(modifiers.is_shift),
                    false => Gesture::Only,
                };
                grid.choose(&rows, index, gesture);
                return true;
            }
            (Key::Named(NamedKey::Enter), Line::Entry(index)) => {
                grid.enter(&rows, index);
                return true;
            }
            (Key::Named(NamedKey::Home), _) if corner => (Line::Head, 0),
            (Key::Named(NamedKey::End), _) if corner => {
                (rows.last().map_or(Line::Head, Line::Entry), width - 1)
            }
            (Key::Named(NamedKey::Home), _) if plain => (line, 0),
            (Key::Named(NamedKey::End), _) if plain => (line, width - 1),
            (Key::Named(NamedKey::PageDown), _) if plain => {
                (grid.page_line(&rows, line, true).unwrap_or(line), column)
            }
            (Key::Named(NamedKey::PageUp), _) if plain => {
                (grid.page_line(&rows, line, false).unwrap_or(line), column)
            }
            (key, _) => match KeyNav::default()
                .grid()
                .reading(direction)
                .interpret(key, modifiers)
            {
                Some(KeyNavMove::Next) if column + 1 < width => (line, column + 1),
                Some(KeyNavMove::Next) => (rows.step_line(line, true), 0),
                Some(KeyNavMove::Previous) if column > 0 => (line, column - 1),
                Some(KeyNavMove::Previous) => (rows.step_line(line, false), width - 1),
                Some(KeyNavMove::NextRow) => (rows.step_line(line, true), column),
                Some(KeyNavMove::PreviousRow) => (rows.step_line(line, false), column),
                _ => return false,
            },
        };
        let ranging = multiple && modifiers.is_shift;
        grid.walk_line(&rows, to, column, line.entry(), ranging);
        if let Some(at) = grid.cursor() {
            self.reveal_across(&at);
        }
        true
    }
}

#[cfg(test)]
#[path = "table.test.rs"]
mod tests;
