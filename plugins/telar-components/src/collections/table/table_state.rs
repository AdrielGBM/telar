//! What a [`table`](crate::table) is built from and keeps: its columns, its rows in the order they are sorted, and what the keyboard, the pointer and a reader do with them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::rc::Rc;

use telar::__markup::{Leased, lease_rows};
use telar::{
    Align, Announcement, Color, CommandScope, CommandTable, ConsumedKeys, Direction, EditCommand,
    FocusRing, Key, KeyNav, KeyNavMove, Memo, NamedKey, OwnerCell, PressedBy, Reactive, ReadSignal,
    Rect, RwSignal, ScrollbarStyle, SortDirection, Sought, Tone, commands_from, effect,
    focus::{self, SetPosition},
    layout_grid, layout_signal, memo, untrack,
};

use crate::collections::table::cell_choice::{CellChoice, cell_keys};
use crate::collections::table::cell_ranges::CellRange;
use crate::collections::table::column_order::{Arranged, HeaderDrag};
use crate::collections::table::column_pins::{ColumnPins, Held, Pin};
use crate::collections::table::content::{
    CellValue, ColumnDecl, ColumnWidth, Declared, LineKey, ListedColumn, Nesting, TableLine,
};
use crate::collections::table::groups::{GroupPath, Groups};
use crate::collections::table::list_form::{ListColumns, ListPlace};
use crate::collections::table::paging::Paging;
use crate::layout::resizable::resize_handle::ResizableTokens;
use crate::overlays::menu::asked_menu::AskedMenu;
use crate::overlays::menu::context_menu::{MenuPlace, TargetCommand, focused_rect};
use crate::shared;
use crate::shared::collection::{Collection, CollectionState, GridCell};
use crate::shared::row_cells::{AcrossRow, HeldControls, across_row, corner_keys};
use crate::shared::rows::{GridRow, Line, RowKey, RowPlaces, RowState, row_fill, selects_all};
use crate::shared::selection::{Gesture, every_key};
use crate::strings;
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
    /// How far each row inside another is set in from it, likewise, in a table whose rows open. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub indent: Option<f32>,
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

/// The widths the user gave the columns resized from their headers, in logical px by the column's key: what [`TableProps::widths`](crate::TableProps::widths) binds, and what an application keeps to give the table its layout back.
pub type ColumnWidths<C> = HashMap<C, f32>;

/// Which column the rows are sorted by, and which way.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableSort<C> {
    /// The key of the column sorted by.
    pub column: C,
    /// Which way: ascending, or descending.
    pub direction: SortDirection,
}

/// How the rows are sorted by a column.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Sorted {
    pub(crate) direction: SortDirection,
    /// Which of the columns they are sorted by it is, counted from one.
    pub(crate) place: usize,
    /// How many columns they are sorted by.
    pub(crate) count: usize,
}

impl Sorted {
    /// What a reader is told of it beside the column's name, for a column the rows are sorted by only where others leave them even: which way the first sorts them is a fact of its own.
    pub(crate) fn described(self) -> Option<String> {
        let key = match self.direction {
            SortDirection::Ascending => strings::SORT_PLACE_ASCENDING,
            SortDirection::Descending => strings::SORT_PLACE_DESCENDING,
        };
        let (place, count) = (self.place.to_string(), self.count.to_string());
        (self.place > 1).then(|| strings::text_with(key, &[("place", &place), ("count", &count)]))
    }
}

/// What the rows are sorted by once the header of `column` is pressed while they are sorted by `sort`: by it, then the other way, then as they were listed; by it alone, or `adding` it after the others and leaving them as they are.
fn next_sort<C: RowKey>(sort: &[TableSort<C>], column: &C, adding: bool) -> Vec<TableSort<C>> {
    let at = sort.iter().position(|sort| sort.column == *column);
    let turned = match at.map(|at| sort[at].direction) {
        None => Some(SortDirection::Ascending),
        Some(SortDirection::Ascending) => Some(SortDirection::Descending),
        Some(SortDirection::Descending) => None,
    };
    let turned = turned.map(|direction| TableSort {
        column: column.clone(),
        direction,
    });
    let mut next = match adding {
        true => sort.to_vec(),
        false => Vec::new(),
    };
    let at = at.filter(|_| adding).unwrap_or(next.len());
    next.splice(at..(at + 1).min(next.len()), turned);
    next
}

/// What the rows are sorted by once `column` sorts them in `direction` while they are sorted by `sort`: turned that way where it stands among the columns they are sorted by already, by it alone where it is none of them, and no longer by it in no direction, the others left as they are.
fn sort_in<C: RowKey>(
    sort: &[TableSort<C>],
    column: &C,
    direction: Option<SortDirection>,
) -> Vec<TableSort<C>> {
    let at = sort.iter().position(|sort| sort.column == *column);
    let turned = direction.map(|direction| TableSort {
        column: column.clone(),
        direction,
    });
    match (at, turned) {
        (None, turned) => turned.into_iter().collect(),
        (Some(at), turned) => {
            let mut next = sort.to_vec();
            next.splice(at..=at, turned);
            next
        }
    }
}

/// The wash of a row or a cell of a grid, at the theme's strengths: the selection's while it is chosen, else the pointer's while it is `hovered`.
pub(crate) fn wash(selected: bool, hovered: bool) -> Option<Color> {
    row_fill(
        &Reactive::default_to(|| Tone::Ink),
        RowState { selected, hovered },
    )
}

/// Whether `holds` has read true, and from then on for as long as its owner stands: for what a table takes on as its content first asks for it and keeps.
pub(crate) fn latched(holds: impl Fn() -> bool + 'static) -> Memo<bool> {
    let held = Cell::new(false);
    memo(move || {
        held.set(held.get() || holds());
        held.get()
    })
}

/// Adds to `above` the rows over the one `key` names among `rows` and those inside them, open or not, answering whether it is there.
fn rows_over<K: RowKey, C: RowKey>(
    rows: &[Rc<TableLine<K, C>>],
    key: &K,
    above: &mut Vec<K>,
) -> bool {
    rows.iter().any(|row| {
        if row.row_key() == Some(key) {
            return true;
        }
        above.extend(row.row_key().cloned());
        let inside = row.rows_inside();
        let found = inside.is_ok_and(|inside| rows_over(&inside, key, above));
        if !found {
            above.pop();
        }
        found
    })
}

/// What a table's grid keeps on top of its role's keys: Home and End with Ctrl or Command, Shift or not, for the first and the last cell, and in a table choosing several rows A with the primary modifier alone held, which chooses every one.
pub(crate) fn grid_keys(multiple: bool) -> ConsumedKeys {
    corner_keys() | every_key(multiple)
}

/// The row on `line` of a table of `rows` rows under its header, as the table counts its lines: the header first.
pub(crate) fn line_place(line: usize, rows: Option<usize>) -> SetPosition {
    SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN.saturating_add(line as u32),
        size: rows.map(|rows| NonZeroU32::MIN.saturating_add(rows as u32)),
    }
}

/// How a cell is laid out in its column, in the header or in a row: its width, and the space from its edges.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct CellBox {
    pub(crate) pad_start: f32,
    pub(crate) pad_end: f32,
    /// Whether a rule stands on its end edge, between it and the next column.
    pub(crate) divides: bool,
    pub(crate) width: Option<f32>,
    pub(crate) basis: Option<f32>,
    pub(crate) grow: f32,
    pub(crate) shrink: f32,
    pub(crate) min_width: f32,
    /// Where it is held while the others scroll, for a column pinned.
    pub(crate) pin: Option<Pin>,
}

impl CellBox {
    /// A cell of `column` in a table of `size`, taking `width`.
    ///
    /// The rule between two columns is drawn half a handle's thickness inside the first, so a column's padding is measured from that rule rather than from where the boxes meet, and what it shows stands as far from the rule on either side, `before` and `after` it, where there is one.
    fn of<C: RowKey>(
        column: &ColumnDecl<C>,
        width: ColumnWidth,
        before: bool,
        after: bool,
        size: ControlSize,
    ) -> Self {
        let pad = TableTokens::current().pad_x(size);
        let rule_off = ResizableTokens::current().thickness() / 2.0;
        let (width, basis, grow, shrink, min_width) = match width {
            ColumnWidth::Fixed(width) => (Some(width), None, 0.0, 0.0, 0.0),
            ColumnWidth::Flex(share) => (None, Some(0.0), share, 1.0, column.min_width),
        };
        Self {
            pad_start: pad - if before { rule_off } else { 0.0 },
            pad_end: pad + if after { rule_off } else { 0.0 },
            divides: after,
            width,
            basis,
            grow,
            shrink,
            min_width,
            pin: None,
        }
    }

    /// A cell of a column standing at `place` in the row of a list of `size`, its words `ring` clear of the cursor's ring on either side: as wide as what it shows but for what the row is, which has the room the others leave, and giving up its room before what stands at the row's end.
    fn listed(place: ListPlace, size: ControlSize, ring: f32) -> Self {
        let pad_start = match place {
            ListPlace::End => ring.max(TableTokens::current().pad_x(size)),
            ListPlace::Main | ListPlace::Details | ListPlace::Unseen => ring,
        };
        Self {
            pad_start,
            pad_end: ring,
            divides: false,
            width: None,
            basis: None,
            grow: if place == ListPlace::Main { 1.0 } else { 0.0 },
            shrink: if place == ListPlace::End { 0.0 } else { 1.0 },
            min_width: 0.0,
            pin: None,
        }
    }

    /// The least it is laid out at, on whole steps of the surface.
    pub(crate) fn least_width(&self) -> f32 {
        layout_grid().snap_size_x(self.width.unwrap_or(self.min_width))
    }
}

/// The width `column` takes: the one it was resized to, never under its narrowest, else its own.
fn width_of<C: RowKey>(column: &ColumnDecl<C>, resized: &ColumnWidths<C>) -> ColumnWidth {
    match resized.get(&column.key) {
        Some(width) => ColumnWidth::Fixed(width.max(column.min_width)),
        None => column.width,
    }
}

/// The least `column` is laid out at, on whole steps of the surface: as wide as it is wherever the columns take more than the view.
pub(crate) fn least_width_of<C: RowKey>(
    column: &ColumnDecl<C>,
    resized: Binding<ColumnWidths<C>>,
) -> f32 {
    let width = resized.with(|resized| width_of(column, resized));
    layout_grid().snap_size_x(match width {
        ColumnWidth::Fixed(width) => width,
        ColumnWidth::Flex(_) => column.min_width,
    })
}

/// What the shares of the columns still flexing are counted in: the smallest of them, where it is under 1, so that any of them together make a whole and fill what the fixed columns leave.
fn unit_of_shares(widths: impl Iterator<Item = ColumnWidth>) -> f32 {
    widths
        .filter_map(|width| match width {
            ColumnWidth::Flex(share) if share > 0.0 => Some(share),
            _ => None,
        })
        .fold(1.0, f32::min)
}

/// A column of a table as its header and its cells use it, the same one for as long as its markup declares one under its key whose cells are laid out alike, whatever else of it changes and wherever it moves.
pub(crate) struct Column<K: 'static, C: RowKey> {
    pub(crate) key: C,
    pub(crate) align: Align,
    pub(crate) wraps: bool,
    /// Whether its cells name their rows.
    pub(crate) heads_rows: bool,
    listed: ReadSignal<Rc<ListedColumn<K, C>>>,
    /// How its cells are laid out now, and as they last were once it is no longer shown.
    pub(crate) cell: Memo<CellBox>,
}

impl<K: 'static, C: RowKey> Column<K, C> {
    /// What it is told from the others by, of which only the key changes from one column shown to another: a cell whose alignment, wrapping or role changes is another cell.
    fn identity_of(column: &ColumnDecl<C>) -> (C, u8, bool, bool) {
        let key = column.key.clone();
        (key, column.align as u8, column.wrap, column.heads_rows)
    }

    pub(crate) fn identity(&self) -> (C, u8, bool, bool) {
        let key = self.key.clone();
        (key, self.align as u8, self.wraps, self.heads_rows)
    }

    pub(crate) fn label(&self) -> String {
        self.listed.with(|column| column.label.get())
    }

    pub(crate) fn is_sortable(&self) -> bool {
        self.listed.with(|column| column.sortable)
    }

    pub(crate) fn is_resizable(&self) -> bool {
        self.listed.with(|column| column.resizable)
    }

    pub(crate) fn is_movable(&self) -> bool {
        self.listed.with(|column| column.movable)
    }

    pub(crate) fn is_pinnable(&self) -> bool {
        self.listed.with(|column| column.pinnable)
    }

    pub(crate) fn is_groupable(&self) -> bool {
        self.listed.with(|column| column.groupable)
    }

    /// What `held`, what its cells in some rows hold, comes to, as the column says it: blank where it comes to nothing, or the column sums nothing up.
    pub(crate) fn said_of(&self, held: Vec<CellValue>) -> String {
        self.listed.with(|column| {
            let comes_to = column
                .aggregate
                .as_ref()
                .map(|aggregate| aggregate.of(held));
            let comes_to = comes_to.filter(|value| *value != CellValue::Empty);
            comes_to.map_or_else(String::new, |value| match &column.aggregate_text {
                Some(say) => say.run(value),
                None => value.in_words(),
            })
        })
    }

    /// The narrowest a resize leaves it.
    pub(crate) fn min_width(&self) -> f32 {
        self.listed.with(|column| column.min_width)
    }
}

pub(crate) type Columns<K, C> = Memo<Vec<Leased<Column<K, C>>>>;

/// The columns `arranged`, in order, in a table of `size` whose columns were resized to `widths`, those pinned held as `held` says.
pub(crate) fn columns_of<K: RowKey, C: RowKey>(
    arranged: Arranged<K, C>,
    widths: Binding<ColumnWidths<C>>,
    size: ControlSize,
    held: Memo<Held>,
) -> Columns<K, C> {
    lease_rows(
        move || arranged.with(|arranged| arranged.columns.to_vec()),
        |column| Column::<K, C>::identity_of(column),
        move |listed| {
            let (key, align, wraps, heads_rows) = listed.with(|column| {
                let key = column.key.clone();
                (key, column.align, column.wrap, column.heads_rows)
            });
            let shown = key.clone();
            let last = Cell::new(None);
            let cell = memo(move || {
                let now = arranged.with(|arranged| {
                    let columns = &arranged.columns;
                    let at = arranged.place(&shown)?;
                    if let Some(place) = arranged.list_place(at) {
                        let placed = columns[at].narrow.is_some();
                        let ring = if placed { shared::gap_sm(size) } else { 0.0 };
                        return Some(CellBox::listed(place, size, ring));
                    }
                    let width = widths.with(|resized| match width_of(&columns[at], resized) {
                        ColumnWidth::Flex(share) => {
                            let all = columns.iter().map(|column| width_of(column, resized));
                            ColumnWidth::Flex(share / unit_of_shares(all))
                        }
                        fixed => fixed,
                    });
                    let after = at + 1 < columns.len();
                    Some(CellBox {
                        pin: Pin::of(arranged, at, held.get(), widths),
                        ..CellBox::of(&columns[at], width, at > 0, after, size)
                    })
                });
                last.set(now.or(last.get()));
                last.get().expect("a column is laid out while it is shown")
            });
            Column {
                key,
                align,
                wraps,
                heads_rows,
                listed,
                cell,
            }
        },
    )
}

/// Those of `every` column, in the order `arranged`, that are drawn.
pub(crate) fn shown_of<K: RowKey, C: RowKey>(
    every: Columns<K, C>,
    arranged: Arranged<K, C>,
) -> Columns<K, C> {
    memo(move || {
        let shown = arranged.with(|arranged| arranged.shown());
        every.with(|every| every[..shown.min(every.len())].to_vec())
    })
}

/// The columns whose cells name their rows, by key and in order.
pub(crate) fn heading_of<K: RowKey, C: RowKey>(columns: Columns<K, C>) -> Memo<Vec<C>> {
    memo(move || {
        columns.with(|columns| {
            let heading = columns.iter().filter(|column| column.heads_rows);
            heading.map(|column| column.key.clone()).collect()
        })
    })
}

/// The least the header and every row are laid out at, which holds all their cells and the lane of the scroll's bar: a narrower table scrolls sideways to show them, and they still end together.
pub(crate) fn least_width<K: RowKey, C: RowKey>(columns: Columns<K, C>) -> Memo<f32> {
    memo(move || {
        let least = |column: &Leased<Column<K, C>>| column.cell.with(CellBox::least_width);
        columns.with(|columns| columns.iter().map(least).sum::<f32>()) + bar_lane()
    })
}

/// The space a row's cells stop short of its end by, where the scroll draws its vertical bar, so the bar never covers the last column or takes the press meant for its splitter, and the row's wash still runs under it.
pub(crate) fn bar_lane() -> f32 {
    ScrollbarStyle::default().width
}

/// Keeps the cursor of `grid` on a column while those of `columns` change under it: when the one it rests on goes, it moves to the next of those that followed it and are still shown, else to the nearest before it.
pub(crate) fn follow_a_removed_column<K: RowKey, C: RowKey>(
    columns: Columns<K, C>,
    grid: Grid<K, C>,
) {
    let previous: RefCell<Vec<C>> = RefCell::default();
    effect(move || {
        let now =
            columns.with(|columns| Vec::from_iter(columns.iter().map(|column| column.key.clone())));
        let before = previous.replace(now.clone());
        let Some(cursor) = grid.cursor().filter(|cursor| !now.contains(&cursor.column)) else {
            return;
        };
        let Some(gone) = before.iter().position(|key| *key == cursor.column) else {
            return;
        };
        let shown = |key: &&C| now.contains(key);
        let next = before[gone..].iter().find(shown);
        if let Some(column) = next.or_else(|| before[..gone].iter().rev().find(shown)) {
            grid.put_cursor(&GridCell {
                row: cursor.row,
                column: column.clone(),
            });
        }
    });
}

/// Shows each page turned to from its top, and rests the cursor of `grid` on its first row where it was on one of the last page, in the column it was in.
pub(crate) fn follow_the_page<K: RowKey, C: RowKey>(table: Table<K, C>) {
    let Some(paging) = table.paging else {
        return;
    };
    let last = Cell::new(paging.shown.peek());
    effect(move || {
        if last.replace(paging.shown.get()) == paging.shown.peek() {
            return;
        }
        if !paging.take_lead() {
            table.places.go_to_top();
        }
        let Some(grid) = table.grid else {
            return;
        };
        let first = table
            .rows
            .peek_with(|rows| rows.first().map(|at| rows[at].id.clone()));
        let resting = grid
            .cursor()
            .filter(|cursor| cursor.row.as_ref().entry().is_some());
        if let (Some(cursor), Some(first)) = (resting, first) {
            grid.put_cursor(&GridCell {
                row: Line::Entry(first),
                column: cursor.column,
            });
        }
    });
}

/// What a reader is told the rows are sorted by, the columns by their labels, those no longer shown left out.
pub(crate) fn sort_words<K: RowKey, C: RowKey>(
    columns: Columns<K, C>,
    sort: &[TableSort<C>],
) -> String {
    let columns = columns.peek();
    let words = sort.iter().filter_map(|TableSort { column, direction }| {
        let shown = columns.iter().find(|shown| shown.key == *column)?;
        let label = untrack(|| shown.label());
        let key = match direction {
            SortDirection::Ascending => strings::SORTED_ASCENDING,
            SortDirection::Descending => strings::SORTED_DESCENDING,
        };
        Some(strings::text_with(key, &[("label", &label)]))
    });
    let words = words.reduce(|columns, next| {
        strings::text_with(
            strings::SORTED_THEN,
            &[("columns", &columns), ("next", &next)],
        )
    });
    match words {
        Some(columns) => strings::text_with(strings::SORTED_BY, &[("columns", &columns)]),
        None => strings::text(strings::NOT_SORTED),
    }
}

pub(crate) type Grid<K, C> = CollectionState<Rc<TableLine<K, C>>, CellAt<K, C>>;

/// A cell of a table, where its cursor rests.
pub(crate) type CellAt<K, C> = GridCell<LineKey<K, C>, C>;

/// The rows a table shows and where they stand among all there are, one value for each row to follow its place by.
#[derive(PartialEq)]
pub(crate) struct Counted<K: RowKey, C: RowKey> {
    pub(crate) rows: Collection<Rc<TableLine<K, C>>>,
    /// How many come before them, or in a grid whose rows open before the first of those inside no other.
    pub(crate) before: usize,
    /// How many there are, `None` where nobody knows, or in a grid whose rows open how many are inside no other.
    pub(crate) total: Option<usize>,
}

impl<K: RowKey, C: RowKey> Counted<K, C> {
    /// Where the totals stand, after every row of every page: among those inside no other in a grid whose rows open, else counted as a line under the header.
    fn totals_place(&self, line: usize, by_level: bool) -> SetPosition {
        let last = self.total.unwrap_or(line);
        match by_level {
            true => SetPosition {
                level: NonZeroU32::MIN,
                position: NonZeroU32::new(last as u32).unwrap_or(NonZeroU32::MIN),
                size: self.total.and_then(|total| NonZeroU32::new(total as u32)),
            },
            false => line_place(last, self.total),
        }
    }

    /// Where a row nested as `nesting` says stands among those beside it, and how deep: those inside no other counted among all there are, where the table holds a part of them.
    fn nested_place(&self, nesting: &Nesting<K, C>) -> SetPosition {
        let (before, among) = match nesting.parent {
            None => (self.before, self.total),
            Some(_) => (0, Some(nesting.among)),
        };
        SetPosition {
            level: nesting.level,
            position: NonZeroU32::MIN.saturating_add((before + nesting.at) as u32),
            size: among.and_then(|among| NonZeroU32::new(among as u32)),
        }
    }
}

/// A table as its rows, its header and its keys use it.
pub(crate) struct Table<K: RowKey, C: RowKey> {
    pub(crate) listed: Memo<Declared<K, C>>,
    /// The columns drawn.
    pub(crate) columns: Columns<K, C>,
    /// Every column, those a list hears and does not draw after the others.
    pub(crate) every: Columns<K, C>,
    /// Whether it is drawn as a list, as a narrow surface has one that asked for it.
    pub(crate) as_list: Memo<bool>,
    /// The columns by where they stand in the rows of a list.
    pub(crate) list: ListColumns<K, C>,
    pub(crate) counted: Memo<Counted<K, C>>,
    /// The columns whose cells name their rows, by key and in order.
    pub(crate) heading: Memo<Vec<C>>,
    /// The least the header and every row are laid out at.
    pub(crate) least_width: Memo<f32>,
    /// The rows shown, those of a page where the table shows one.
    pub(crate) rows: Memo<Collection<Rc<TableLine<K, C>>>>,
    /// The rows open, by key.
    pub(crate) expanded: Binding<HashSet<K>>,
    /// Whether a row opens, or one has while the table stood: the rows then say how deep they are, and keep a place for the mark that opens them.
    pub(crate) nests: Memo<bool>,
    /// Every row, on whatever page, those inside the open ones among them.
    pub(crate) all: Memo<Collection<Rc<TableLine<K, C>>>>,
    pub(crate) paging: Option<Paging>,
    /// Whether a column's cells may run onto more lines than one, or one's have while the table stood: rows once measured stay so.
    pub(crate) wraps: Memo<bool>,
    /// The columns its rows are gathered by, the outermost first.
    pub(crate) grouped_by: Binding<Vec<C>>,
    /// The groups its rows are gathered in, `None` inside while they are in none.
    pub(crate) groups: Memo<Groups<K, C>>,
    /// Those shut.
    pub(crate) collapsed: Binding<HashSet<GroupPath<C>>>,
    /// Whether a last row sums up the others while there are any.
    pub(crate) sums_up: bool,
    /// The last row, where the table has one and rows to sum up.
    pub(crate) totals: Memo<Option<Rc<TableLine<K, C>>>>,
    /// Whether a row holds something to show under it, or one has while the table stood: its rows, no longer alike in height, are then measured each.
    pub(crate) details: Memo<bool>,
    pub(crate) places: RowPlaces,
    /// The cursor, the selection and activation of a table its caller made a grid.
    pub(crate) grid: Option<Grid<K, C>>,
    /// The order the person put the columns in, by key, which tells the caller of each change written through it: theirs.
    pub(crate) order: Binding<Vec<C>>,
    /// The columns the person pinned at either edge, by key, which tells the caller of each change written through it: theirs.
    pub(crate) pins: Binding<ColumnPins<C>>,
    /// Whether a column is pinned, or one was while the table stood.
    pub(crate) pinned: Memo<bool>,
    /// The columns in the order they stand in.
    pub(crate) arranged: Arranged<K, C>,
    /// The headers, as the pointer carries one.
    pub(crate) header_drag: OwnerCell<Rc<HeaderDrag<C>>>,
    /// What a reader is told of what the person did.
    pub(crate) said: RwSignal<Announcement>,
    /// The cells chosen of a grid whose cells are, rather than its rows.
    pub(crate) cells: Option<CellChoice<K, C>>,
    /// The cells that hold controls.
    pub(crate) controls: HeldControls<CellAt<K, C>>,
    /// What the rows are sorted by, which tells a reader and the caller of each change written through it: the person's.
    pub(crate) sort: Binding<Vec<TableSort<C>>>,
    /// The menu of a header, asked for on one at a time.
    pub(crate) header_menu: AskedMenu,
    /// The column of the header its menu was last asked for on.
    pub(crate) asked_about: RwSignal<Option<C>>,
    pub(crate) widths: Binding<ColumnWidths<C>>,
    /// The header's height, and the least a row stands at.
    pub(crate) row_height: f32,
    /// The way the table is read, which side of its rows is their end.
    pub(crate) direction: Memo<Direction>,
}

impl<K: RowKey, C: RowKey> Clone for Table<K, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey, C: RowKey> Copy for Table<K, C> {}

impl<K: RowKey, C: RowKey> Table<K, C> {
    pub(crate) fn grid(&self) -> Grid<K, C> {
        self.grid.expect("only a grid is walked by a cursor")
    }

    /// The row the keys act on while the cursor rests on no row listed, subscribing the caller: the row the grid's state acts from, else the first. Kept built, so Enter always reaches it.
    fn acting_row(&self, rows: &Collection<Rc<TableLine<K, C>>>) -> Option<usize> {
        self.grid().at(rows).or_else(|| rows.first())
    }

    pub(crate) fn size(&self) -> ControlSize {
        self.places.size()
    }

    /// How much of the width of the view the rows' cells have, followed: what a line of one cell takes, however far the columns run past it. `None` until the scroll is laid out.
    pub(crate) fn width_in_view(&self) -> Option<f32> {
        let view = self.places.viewport().rect().get().width;
        (view > 0.0).then(|| (view - bar_lane()).max(0.0))
    }

    /// How much of the bottom of the view the totals are held over, which what is brought into view stops short of, followed.
    pub(crate) fn footer_height(&self) -> f32 {
        match self.totals.with(Option::is_some) {
            true => match self.as_list.get() {
                true => self.list_row_height(),
                false => self.row_height,
            },
            false => 0.0,
        }
    }

    /// The keys of the rows built wherever the view is: in a grid that of the row the keys act on, and in a table, whose reader walks only the rows that exist, every one.
    pub(crate) fn kept_rows(&self) -> Vec<(LineKey<K, C>, usize)> {
        self.rows.with(|rows| match self.grid {
            Some(_) => {
                let acting = self.acting_row(rows).map(|at| rows[at].built_under());
                Vec::from_iter(acting)
            }
            None => rows.iter().map(|row| row.built_under()).collect(),
        })
    }

    /// The row the application keyed `key`, by what it is built under now.
    pub(crate) fn sought(&self, key: &K) -> Sought<(LineKey<K, C>, usize)> {
        let named = LineKey::Row(key.clone());
        if let Some(row) = self
            .rows
            .with(|rows| Some(rows[rows.position(&named)?].built_under()))
        {
            return Sought::Row(row);
        }
        let elsewhere = self.paging.zip(self.all.with(|rows| rows.position(&named)));
        if let Some((paging, at)) = elsewhere {
            let all = self.all;
            return Sought::Shut(Rc::new(move || paging.turn_to_line(&all.peek(), at)));
        }
        let mut above = Vec::new();
        let listed = self.listed;
        let inside = self.nests.get()
            && untrack(|| listed.with(|listed| rows_over(&listed.rows, key, &mut above)));
        if !inside {
            return Sought::Gone;
        }
        let (table, top) = (*self, above.first().unwrap_or(key).clone());
        Sought::Shut(Rc::new(move || {
            table.open_groups_over(&top);
            if !above.is_empty() {
                table
                    .expanded
                    .update(|open| open.extend(above.iter().cloned()));
            }
            let at = untrack(|| table.all.with(|rows| rows.position(&named)));
            if let Some((paging, at)) = table.paging.zip(at) {
                paging.turn_to_line(&table.all.peek(), at);
            }
        }))
    }

    /// Whether the table is a grid whose rows open, which a reader walks by how deep each is.
    pub(crate) fn is_tree(&self) -> bool {
        self.grid.is_some() && self.nests.get()
    }

    /// Opens the groups the row `key`, inside no other, stands in.
    fn open_groups_over(&self, key: &K) {
        let over = self
            .groups
            .peek_with(|groups| groups.over(&|row| row.row_key() == Some(key)));
        let shut =
            |collapsed: &HashSet<GroupPath<C>>| over.iter().any(|group| collapsed.contains(group));
        if self.collapsed.peek_with(shut) {
            self.collapsed
                .update(|collapsed| collapsed.retain(|group| !over.contains(group)));
        }
    }

    pub(crate) fn is_open(&self, id: &LineKey<K, C>) -> bool {
        match id {
            LineKey::Row(key) => self.expanded.with(|open| open.contains(key)),
            LineKey::Group(path) => self.collapsed.with(|collapsed| !collapsed.contains(path)),
            LineKey::Panel(_) | LineKey::Totals => false,
        }
    }

    fn open(&self, id: &LineKey<K, C>) {
        match id {
            LineKey::Row(key) => self.expanded.update(|open| {
                open.insert(key.clone());
            }),
            LineKey::Group(path) => self.collapsed.update(|collapsed| {
                collapsed.remove(path);
            }),
            LineKey::Panel(_) | LineKey::Totals => {}
        }
    }

    /// Shuts the row `id` and every one open beneath it, so opening it again shows the rows inside it shut, or the group `id`, which opens again as it was.
    fn shut(&self, id: &LineKey<K, C>) {
        if let LineKey::Group(path) = id {
            self.collapsed.update(|collapsed| {
                collapsed.insert(path.clone());
            });
            return;
        }
        let rows = self.all.peek();
        let beneath = |row: &Rc<TableLine<K, C>>| {
            std::iter::successors(row.parent_row(), |row| row.parent_row()).any(|row| row.id == *id)
        };
        self.expanded.update(|open| {
            let beneath = rows.iter().filter(|row| beneath(row));
            let shut = beneath.map(|row| &row.id).chain([id]);
            for key in shut.filter_map(LineKey::row) {
                open.remove(key);
            }
        });
    }

    /// Opens or shuts the row `id`, as a press on its mark does, the cursor of a grid and the keyboard going to its first cell.
    pub(crate) fn toggle(&self, id: &LineKey<K, C>) {
        if let Some(grid) = self.grid {
            if let Some(first) = self.columns.peek().first() {
                grid.put_cursor(&GridCell {
                    row: Line::Entry(id.clone()),
                    column: first.key.clone(),
                });
            }
            grid.take_focus();
        }
        match untrack(|| self.is_open(id)) {
            true => self.shut(id),
            false => self.open(id),
        }
    }

    /// What the row `id` of a grid is washed with, at the theme's strengths: the selection's wash while it is chosen, else the pointer's while `hovered`, and nothing where cells are chosen rather than rows, nor for the totals, which a press does nothing to.
    pub(crate) fn wash(&self, id: &LineKey<K, C>, hovered: bool) -> Option<Color> {
        if self.cells.is_some() || *id == LineKey::Totals {
            return None;
        }
        wash(self.grid().selection().is_selected(id), hovered)
    }

    /// The keyboard's ring on the cell `at` of a grid while the cursor rests there.
    pub(crate) fn ring(&self, at: &CellAt<K, C>) -> Option<FocusRing> {
        self.grid().shows_cursor(at).then(shared::focus_ring)
    }

    /// Where the header stands, before every row. `None` in a grid whose rows open, whose rows say how deep they are and where among those beside them, which it is neither.
    pub(crate) fn header_place(&self) -> Option<SetPosition> {
        (!self.is_tree()).then(|| line_place(0, self.counted.with(|counted| counted.total)))
    }

    /// Which way `column` sorts the rows, where it orders them before any other: a document may say it of one header at a time.
    pub(crate) fn leading_sort(&self, column: &C) -> Option<SortDirection> {
        let first = self.sorted_by(column).filter(|sorted| sorted.place == 1);
        first.map(|sorted| sorted.direction)
    }

    /// Where the row `id` stands among the rows as they are ordered now, its header counted first, or in a grid whose rows open among those beside it and how deep: worked out again as the rows change, and heard by the row only where it moved or their number changed. A row no longer among them stays where it last stood.
    pub(crate) fn place_of(&self, id: LineKey<K, C>) -> Memo<SetPosition> {
        let (counted, nests, nested) = (self.counted, self.nests, self.grid.is_some());
        let last = Cell::new(line_place(0, None));
        memo(move || {
            counted.with(|counted| {
                if let Some(at) = counted.rows.position(&id) {
                    let nesting = counted.rows[at].nesting.as_ref();
                    let by_level = nested && nests.get();
                    last.set(match nesting.filter(|_| nested) {
                        Some(nesting) => counted.nested_place(nesting),
                        None if id == LineKey::Totals => {
                            let over = counted.rows.iter().take(at);
                            let beside = over.filter(|row| {
                                !by_level
                                    || row.nesting.as_ref().is_some_and(|row| row.parent.is_none())
                            });
                            counted.totals_place(counted.before + beside.count() + 1, by_level)
                        }
                        None => line_place(counted.before + at + 1, counted.total),
                    });
                }
            });
            last.get()
        })
    }

    /// Whether `column` is the first shown, where the marks that open rows stand.
    pub(crate) fn leads(&self, column: &C) -> bool {
        self.columns
            .with(|columns| columns.first().is_some_and(|first| first.key == *column))
    }

    /// How many rows deep the row `id` is, one for a row inside none, and as deep as it last was once it is no longer listed.
    pub(crate) fn level_of(&self, id: LineKey<K, C>) -> Memo<u32> {
        let counted = self.counted;
        let last = Cell::new(1);
        memo(move || {
            counted.with(|counted| {
                let nesting = |at: usize| counted.rows[at].nesting.as_ref();
                if let Some(nesting) = counted.rows.position(&id).and_then(nesting) {
                    last.set(nesting.level.get());
                }
            });
            last.get()
        })
    }

    pub(crate) fn sorted_by(&self, column: &C) -> Option<Sorted> {
        self.sort.with(|sort| {
            let at = sort.iter().position(|sort| sort.column == *column)?;
            Some(Sorted {
                direction: sort[at].direction,
                place: at + 1,
                count: sort.len(),
            })
        })
    }

    /// Scrolls the least distance across that brings the cell `at` into view, clear of the columns pinned at its edges and once it is built; its row's place brings it into view down.
    pub(crate) fn reveal_across(&self, at: &CellAt<K, C>) {
        // One that is the whole of its row stays in view by itself.
        if at.row.as_ref().entry().is_some_and(GridRow::is_one_cell) {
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
        self.reveal_span(&at.column, cell.peek());
    }

    /// Scrolls the least distance across that brings into view what of `column` is laid out at `cell`, unless it is held in view, and nothing down.
    pub(crate) fn reveal_span(&self, column: &C, cell: Rect) {
        let viewport = self.places.viewport();
        let held = untrack(|| self.pin_of(column)).is_some();
        if held || viewport.rect().peek().height <= 0.0 {
            return;
        }
        let (_, y) = viewport.peek_offset();
        viewport.reveal_rect(Rect::new(cell.x, y, cell.width, 0.0), 0.0);
    }

    /// Puts the cursor on the cell `at` and the keyboard on the grid, as a reader moving to that cell asks.
    pub(crate) fn reach(&self, at: &CellAt<K, C>) {
        self.grid().reach(at);
        self.reveal_across(at);
    }

    /// Sorts the rows by `column`, ascending the first time and the other way each time after.
    pub(crate) fn sort_by(&self, column: &Column<K, C>, adding: bool) {
        if !untrack(|| column.is_sortable()) {
            return;
        }
        self.sort
            .set(next_sort(&self.sort.peek(), &column.key, adding));
    }

    pub(crate) fn is_sorted(&self) -> bool {
        self.sort.with(|sort| !sort.is_empty())
    }

    /// Which way the column `about` names sorts the rows, `None` while it does not, as a value that can be written: see [`sort_in`].
    pub(crate) fn direction_of(
        &self,
        about: Reactive<Option<C>>,
    ) -> Binding<Option<SortDirection>> {
        self.sort.bind(
            move |sort| {
                let column = about.get()?;
                let sort = sort.iter().find(|sort| sort.column == column);
                sort.map(|sort| sort.direction)
            },
            move |sort, direction| {
                if let Some(column) = untrack(|| about.get()) {
                    *sort = sort_in(sort, &column, direction);
                }
            },
        )
    }

    /// Sorts the rows by the column `about` names too, ascending, after those they are sorted by.
    pub(crate) fn add_to_sort(&self, about: Reactive<Option<C>>) {
        let Some(column) = untrack(|| about.get()) else {
            return;
        };
        self.sort.update(|sort| {
            sort.push(TableSort {
                column,
                direction: SortDirection::Ascending,
            });
        });
    }

    /// Whether the header of `column` answers the context menu with one of its own, followed.
    pub(crate) fn has_menu(&self, column: &Column<K, C>) -> bool {
        self.cells.is_some()
            || column.is_sortable()
            || column.is_movable()
            || column.is_pinnable()
            || column.is_groupable()
    }

    /// The column `about` names, while the table has it, followed.
    pub(crate) fn column(&self, about: Reactive<Option<C>>) -> Option<Leased<Column<K, C>>> {
        let about = about.get()?;
        self.every
            .with(|every| every.iter().find(|column| column.key == about).cloned())
    }

    /// The column a header's menu was asked for on, while the table has it, followed.
    pub(crate) fn asked_column(&self) -> Option<Leased<Column<K, C>>> {
        let about = self.asked_about;
        self.column(Reactive::of(move || about.get()))
    }

    /// Whether the column `about` names sorts the rows, followed.
    pub(crate) fn can_sort_by(&self, about: Reactive<Option<C>>) -> bool {
        self.column(about)
            .is_some_and(|column| column.is_sortable())
    }

    /// Chooses every cell of the column a header's menu was asked for on, in `cells`.
    pub(crate) fn choose_asked_column(&self, cells: CellChoice<K, C>) {
        if let Some(column) = self.asked_about.peek() {
            cells.only(CellRange::column(&column));
            cells.say_size_now();
        }
    }

    /// Opens the menu of the header of `column` as `place` says it was asked for.
    pub(crate) fn ask_header(&self, column: &C, place: MenuPlace) {
        self.asked_about.set(Some(column.clone()));
        self.header_menu.ask(place);
    }

    /// Opens the menu of the header of `column` under it, for the keyboard, which is in it or has the cursor there.
    pub(crate) fn ask_header_from_keyboard(&self, column: &C) {
        let header = self.grid.and_then(|grid| {
            let at = GridCell {
                row: Line::Head,
                column: column.clone(),
            };
            let node = focus::node_of(grid.built().get(&at)?)?;
            Some(telar::anchor_rect(node, &layout_signal(node)?))
        });
        if let Some(under) = header.or_else(focused_rect) {
            self.ask_header(column, MenuPlace::FromKeyboard(under));
        }
    }

    /// The column whose header the cursor of a grid rests on, where that header has a menu.
    fn asked_from_cursor(&self) -> Option<C> {
        let cursor = self.grid?.cursor().filter(|at| at.row == Line::Head)?;
        let columns = self.columns.peek();
        let column = columns.iter().find(|column| column.key == cursor.column)?;
        untrack(|| self.has_menu(column)).then_some(cursor.column)
    }

    /// What keys run while the keyboard is on the rows, beside those of the grid's own: the context-menu key on a header with a menu, left elsewhere to whatever is around the table.
    pub(crate) fn commands(&self) -> Vec<CommandTable> {
        let table = *self;
        if table.grid.is_none() {
            return Vec::new();
        }
        let asks = commands_from(
            CommandScope::Within,
            move || match table.asked_from_cursor() {
                Some(_) => vec![TargetCommand::Ask],
                None => Vec::new(),
            },
            move |TargetCommand::Ask| {
                if let Some(column) = table.asked_from_cursor() {
                    table.ask_header_from_keyboard(&column);
                }
            },
        );
        let copies = table.cells.map(|cells| {
            commands_from(
                CommandScope::Within,
                move || match table.has_cells_to_copy(cells) {
                    true => vec![EditCommand::Copy],
                    false => Vec::new(),
                },
                move |_| table.copy_cells(cells),
            )
        });
        let asks = CommandTable::from(asks);
        copies.map(Into::into).into_iter().chain([asks]).collect()
    }

    /// What a press on the header of `column` in a grid does: sorts by it.
    pub(crate) fn press_header(&self, column: &Column<K, C>, by: PressedBy) {
        let at = GridCell {
            row: Line::Head,
            column: column.key.clone(),
        };
        self.grid().put_cursor(&at);
        self.sort_by(column, telar::modifiers().is_shift);
        self.press(&at, by);
    }

    /// Whether several of its rows, or of its cells, can be chosen.
    pub(crate) fn chooses_several(&self) -> bool {
        self.cells.is_some() || self.grid().selection().is_multiple()
    }

    /// The keys the grid keeps with its cursor where it is.
    pub(crate) fn keys(&self) -> ConsumedKeys {
        let grid = self.grid();
        let of_cells = self.cells.map_or(ConsumedKeys::EMPTY, |_| cell_keys());
        grid_keys(self.chooses_several()) | of_cells | self.controls.kept(grid.cursor().as_ref())
    }

    /// What a press on the cell `at` of a grid does: on the row over a group opens or shuts it, and anywhere else but on the header chooses its row, or the cell itself where cells are chosen, as the modifiers held say, activating the row on a double press.
    pub(crate) fn press(&self, at: &CellAt<K, C>, by: PressedBy) {
        if let Line::Entry(id @ LineKey::Group(_)) = &at.row {
            self.toggle(id);
            return;
        }
        let (grid, on) = (self.grid(), self.grid().cursor());
        if self.cells.is_some_and(|cells| cells.ends_stroke(at, by)) {
            return;
        }
        grid.press(at, by, |rows, index, gesture| {
            let chosen = match self.cells {
                Some(cells) => cells.press(at, on.as_ref(), telar::modifiers()),
                None => grid.choose(rows, index, gesture),
            };
            grid.put_cursor(at);
            chosen
        });
    }

    /// Where the arrow along a row takes the cursor of a grid whose rows open from the cell at `column` of `line`, opening or shutting its row instead where [`across_row`] says so: past neither end of the row, but up from its first cell to that of the row it is inside.
    fn go_along(
        &self,
        rows: &Collection<Rc<TableLine<K, C>>>,
        line: Line,
        column: usize,
        onward: bool,
        width: usize,
    ) -> (Line, usize) {
        let row = line.entry().map(|at| &rows[at]);
        // The cursor came along another column than the first where the line is one cell, and goes on along it.
        let one_cell = row.is_some_and(|row| row.id.is_one_cell());
        if one_cell && onward {
            return (line, column);
        }
        let opens = row.filter(|row| row.opens());
        let open = opens.map(|row| self.is_open(&row.id));
        match (across_row(onward, one_cell || column == 0, open), row) {
            (AcrossRow::Open, Some(row)) => self.open(&row.id),
            (AcrossRow::Shut, Some(row)) => self.shut(&row.id),
            (AcrossRow::Step, _) if onward => return (line, (column + 1).min(width - 1)),
            (AcrossRow::Step, _) => return (line, column.saturating_sub(1)),
            (AcrossRow::Climb, Some(row)) => {
                let over = row.parent_row().and_then(|row| rows.position(&row.id));
                return (over.map_or(line, Line::Entry), 0);
            }
            (_, None) => {}
        }
        (line, column)
    }

    pub(crate) fn on_key(&self, key: &Key, direction: Direction) -> bool {
        let columns = self.columns.peek();
        let width = columns.len();
        if width == 0 {
            return false;
        }
        let grid = self.grid();
        let rows = grid.entries();
        let acting = self.acting_row(&rows).map_or(Line::Head, Line::Entry);
        let as_list = self.as_list.peek();
        if as_list && rows.is_empty() {
            return false;
        }
        // The rows of a list go round from the last to the first, with no header between them.
        let step = |line: Line, onward: bool| match rows.step_line(line, onward) {
            Line::Head if as_list => rows.step_line(Line::Head, onward),
            to => to,
        };
        let place = |at: &CellAt<K, C>| columns.iter().position(|column| column.key == at.column);
        let (line, column) = grid
            .cursor()
            .and_then(|at| Some((rows.line_of(&at)?, place(&at)?)))
            .filter(|(line, _)| !(as_list && *line == Line::Head))
            .unwrap_or((acting, 0));
        let cursor = grid.cursor();
        if self.controls.act(cursor.as_ref(), key) {
            return true;
        }
        if let (Line::Entry(at), Key::Named(NamedKey::Enter | NamedKey::Space)) = (line, key)
            && rows[at].group().is_some()
            && telar::modifiers().is_plain()
        {
            self.toggle(&rows[at].id);
            return true;
        }
        if let Some(cells) = self.cells
            && self.cell_key(cells, key, &rows, (line, column), direction)
        {
            return true;
        }
        let modifiers = telar::modifiers();
        let multiple = grid.selection().is_multiple();
        let corner = !modifiers.is_alt && (modifiers.is_ctrl || modifiers.is_meta);
        let plain = modifiers.is_plain();
        let (to, column) = match (key, line) {
            (Key::Char(_), _) if multiple && selects_all() => {
                grid.choose_all(&rows);
                return true;
            }
            (Key::Named(NamedKey::Enter | NamedKey::Space), Line::Head) => {
                self.sort_by(&columns[column], modifiers.is_shift);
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
                Some(along @ (KeyNavMove::Next | KeyNavMove::Previous)) if self.nests.peek() => {
                    let onward = along == KeyNavMove::Next;
                    self.go_along(&rows, line, column, onward, width)
                }
                Some(KeyNavMove::Next) if column + 1 < width => (line, column + 1),
                Some(KeyNavMove::Next) => (step(line, true), 0),
                Some(KeyNavMove::Previous) if column > 0 => (line, column - 1),
                Some(KeyNavMove::Previous) => (step(line, false), width - 1),
                Some(KeyNavMove::NextRow) => (step(line, true), column),
                Some(KeyNavMove::PreviousRow) => (step(line, false), column),
                _ => return false,
            },
        };
        let to = match to {
            Line::Head if as_list => rows.first().map_or(to, Line::Entry),
            _ => to,
        };
        let ranging = multiple && modifiers.is_shift;
        // A row opened or shut on the way is listed anew.
        let rows = grid.entries();
        let column = columns[column].key.clone();
        grid.walk_line(&rows, to, column, line.entry(), ranging);
        if let Some(at) = grid.cursor() {
            self.reveal_across(&at);
            if let Some(cells) = self.cells {
                cells.follow(&at);
            }
        }
        true
    }
}

#[cfg(test)]
#[path = "table.test.rs"]
mod tests;
