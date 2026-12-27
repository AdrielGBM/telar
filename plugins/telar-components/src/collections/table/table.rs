//! [`table`]: rows of data under a header of columns, declared in its markup, sorted by a column and resized from its header's edge: read as a table, or, where its rows are chosen or acted on, walked cell by cell as a grid with only the rows on screen built.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, Align, AlignItems, Border, BorderRadius, Clip, ClippedItem, ConsumedKeys,
    Container, Direction, Handler, JustifyContent, Key, KeyNav, KeyNavMove, LayoutError,
    LayoutItem, LayoutScrollArea, LayoutStyle, Memo, NamedKey, Press, PressedBy, Props, Reactive,
    ReadSignal, Rect, RectStyle, Region, RwSignal, ScrollbarStyle, ShapeStyle, Size, SortDirection,
    Sought, StyledContainer, Text, TextAlign, TextWrap, Tone, box_item, children,
    focus::{self, Role, SetPosition},
    layout_signal, memo, signal, untrack, use_direction_at,
};

use crate::EmptyContent;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::table::content::{
    ColumnDecl, ColumnWidth, Declared, SortKey, TableContent, TableLine,
};
use crate::layout::resizable::resize_handle::{
    ResizableTokens, ResizeEdge, ResizeHandleProps, SizeEdit, resize_handle,
};
use crate::shared::collection::{Collection, CollectionState, GridCell, KeyboardOn};
use crate::shared::row_cells::corner_keys;
use crate::shared::rows::{
    Line, Overscan, RowKey, RowPlaces, RowState, row_wash, with_empty_state,
};
use crate::shared::selection::{Gesture, RowSelection, Selection, every_key};
use crate::{shared, strings};
use telar::{Binding, ControlSize};

const OVERSCAN: usize = 4;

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
        crate::collections::list::list::scaled_row_height(self.row_height, size)
    }
}

/// The widths the user gave the columns resized from their headers, in logical px by column id: what [`TableProps::widths`] binds, and what an application keeps to give the table its layout back.
pub type ColumnWidths = BTreeMap<Arc<str>, f32>;

/// Which column the rows are sorted by, and which way.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableSort {
    /// The id of the column sorted by.
    pub column: Arc<str>,
    /// Which way: ascending, or descending.
    pub direction: SortDirection,
}

/// Rows of data under a header of columns, declared in its markup: [`table_column`](crate::table_column)s, then [`table_row`](crate::table_row)s written by hand or in a `for … key` loop, each holding a [`cell`](crate::cell) per column.
///
/// It fills the height its parent gives it and scrolls within it, header held at the top. A [sortable](crate::TableColumnProps::sortable) column's header sorts the rows by it, and again the other way; a [resizable](crate::TableColumnProps::resizable) one holds a splitter on its inline-end edge, the [`resize_handle`] a reader hears as "Resize Name column" with the column's width as its value: dragged, or focused with Tab and stepped with the arrow keys, Home taking it to its narrowest and Escape putting a drag back. A column resized keeps the width it was given in [`widths`](Self::widths) as though it were fixed, so the flexible columns left share what the fixed ones leave, and columns that add up to more than the table scroll it sideways.
///
/// What it is to a reader follows what the caller hands it:
///
/// - **A table**, read with a reader's own table commands, while it takes none of [`selection`](Self::selection), [`on_change`](Self::on_change) and [`on_activate`](Self::on_activate). Every row is built, since those commands walk only rows that exist and a reader moving through a table tells the application nothing, so it suits rows of a modest number. A sortable header holds a button that sorts by it, a Tab stop of its own.
/// - **A grid**, one Tab stop walked cell by cell, once it takes any of them. It builds only the rows on screen and the row of the keyboard's cursor, so thousands of rows cost what a screenful does. The arrows, Home and End move along a row, Ctrl with them to the table's corners, Page Up and Page Down by a screenful; Enter, Space or a press on a row's cell chooses the row, and on a sortable column's header sorts by it. Bound to a [`Selection::Many`], the grid says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter on a row, or a second press on it soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
///
/// Every row stands at [`TableTokens::row_height`], unless a column [wraps](crate::TableColumnProps::wrap): then each row is as tall as its tallest cell.
#[derive(Props)]
#[props(former(columns = "write a `table_column` for each", rows = "write a `table_row` for each, in a `for` with a `key`", on_sort = on_sort_change, selection_mode = "bind `selection:` to a `Selection::One` or a `Selection::Many`", selected = selection, selected_rows = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", on_selection_change = on_change, empty_label = "write an `empty_state slot:\"empty\"`", color = "the theme decides it"))]
pub struct TableProps<K: RowKey> {
    /// The columns and the rows.
    #[props(default)]
    pub children: TableContent<K>,
    /// How large the rows and the header are drawn: their height, padding, text and sort marks, and the message shown while there are no rows, as [`ControlSize`] works them out. What a [`cell`](crate::cell) draws of its own is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// The sort, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a header sets. `None` (the default) is a table that keeps its own, starting unsorted.
    #[props(some, into, default)]
    pub sort: Option<Binding<Option<TableSort>>>,
    /// Fired with the sort a header asked for.
    #[props(some, default)]
    pub on_sort_change: Option<Handler<fn(TableSort)>>,
    /// Whether the table orders its rows by the sort itself. On by default; off for rows the application orders as it hears [`on_sort_change`](Self::on_sort_change), rows fetched sorted, which the table then shows as given.
    #[props(default = true)]
    pub sort_rows: bool,
    /// The widths of the columns resized, a signal or a part of a value one holds, which a drag or a key on a splitter sets. `None` (the default) is a table that keeps its own, starting with every column at its own width.
    #[props(some, into, default)]
    pub widths: Option<Binding<ColumnWidths>>,
    /// Runs with the widths of the columns resized, by column id, each time the person resizes one: whenever a splitter's drag or key step moves it, and again with the widths before a drag when Escape puts it back. A change written through `widths` by the app does not run it.
    #[props(some, default)]
    pub on_widths_change: Option<Handler<fn(ColumnWidths)>>,
    /// The rows chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). Makes the table a grid. `None` (the default) chooses none, unless [`on_change`](Self::on_change) or [`on_activate`](Self::on_activate) is handed, which chooses one row at a time, kept by the table itself.
    #[props(some, into, default)]
    pub selection: Option<Selection<K>>,
    /// Runs with the rows chosen, by key, each time the person changes which are: one at most in a [`Selection::One`], in the order they were chosen in a [`Selection::Many`]. A change written through `selection` by the app does not run it. Makes the table a grid.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Vec<K>)>>,
    /// Fired with the key of a row acted on: Enter on one of its cells, or a second press on it soon after a first, each choosing it alone. Makes the table a grid. The header is never activated: Enter or a press there sorts.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What the application brings a row into view with, by its key, built or not, moving neither the focus nor the selection: see [`RowsHandle`]. `None` (the default) leaves the view to the person and the keyboard.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// What a reader calls the table: "Assets", "Version history".
    #[props(into)]
    pub label: Reactive<String>,
    /// What the table shows under its header while it has no rows: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as the last row goes. Nothing written (the default) shows one titled by the localized `telar_components.nothing_to_show` message.
    #[props(default)]
    pub empty: EmptyContent,
}

/// What a column is laid out and operated by, apart from its label: the table is built again when it changes.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ColumnShape {
    id: Arc<str>,
    width: (bool, u32),
    align: u8,
    sortable: bool,
    resizable: bool,
    min_width: u32,
    wrap: bool,
}

impl ColumnShape {
    fn of(column: &ColumnDecl) -> Self {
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
struct Walked<K: RowKey> {
    selection: Selection<K>,
    on_activate: Option<Handler<fn(K)>>,
}

/// What a table keeps between its builds: everything its props say, apart from what it holds.
struct Setup<K: RowKey> {
    size: ControlSize,
    sort: Binding<Option<TableSort>>,
    on_sort_change: Option<Handler<fn(TableSort)>>,
    sort_rows: bool,
    widths: Binding<ColumnWidths>,
    grid: Option<Walked<K>>,
    handle: Option<RowsHandle<K>>,
    label: Reactive<String>,
    empty: EmptyContent,
}

/// Rows of data under a header of sortable, resizable columns, read as a table, or walked cell by cell as a grid where its rows are chosen or acted on.
///
/// Its content is refused where it breaks what a table holds, as the markup's author is told: two columns or two rows sharing a key, and a row with more cells than there are columns.
pub fn table<K: RowKey>(props: TableProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TableProps {
        children,
        size,
        sort,
        on_sort_change,
        sort_rows,
        widths,
        on_widths_change,
        selection,
        on_change,
        on_activate,
        handle,
        label,
        empty,
    } = props;
    empty.check()?;
    let declared = children.declared();
    untrack(|| declared.get())?;
    let listed = move || {
        declared
            .get()
            .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
    };
    let setup = Rc::new(Setup {
        size,
        sort: sort.unwrap_or_else(|| signal(None).into()),
        on_sort_change,
        sort_rows,
        widths: shared::heard(
            widths.unwrap_or_else(|| signal(ColumnWidths::new()).into()),
            on_widths_change,
        ),
        grid: (selection.is_some() || on_change.is_some() || on_activate.is_some()).then(|| {
            Walked {
                selection: Selection::heard(selection, on_change),
                on_activate,
            }
        }),
        handle,
        label,
        empty,
    });
    let shape = move || {
        listed()
            .columns
            .iter()
            .map(|column| ColumnShape::of(column))
            .collect::<Vec<_>>()
    };
    let table = Region::new(
        LayoutStyle::column().grow(1.0).min_height(0.0),
        shape,
        move |_| built(&setup, untrack(listed), listed),
    )?;
    Ok(box_item(table))
}

/// The table as `declared` lays out its columns, its rows following what `listed` reads.
fn built<K: RowKey>(
    setup: &Rc<Setup<K>>,
    declared: Declared<K>,
    listed: impl Fn() -> Declared<K> + Copy + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let columns = declared.columns;
    let ordered = {
        let (columns, setup) = (columns.clone(), setup.clone());
        let order = memo(move || {
            let sort = setup.sort_rows.then(|| setup.sort.get()).flatten();
            Order::of(listed().rows, sorted_column(&columns, sort.as_ref()))
        });
        memo(move || order.with(Order::sorted))
    };
    let labels = memo(move || {
        let columns = listed().columns;
        columns.iter().map(|column| column.label.get()).collect()
    });
    let size = setup.size;
    let row_height = TableTokens::current().row_height(size);
    let wraps = columns.iter().any(|column| column.wrap);

    let mut made: Option<Rc<Table<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().grow(1.0), |viewport| {
        let places = RowPlaces::new(viewport, size, row_height, wraps).under_header(row_height);
        let grid = setup.grid.as_ref().map(|walked| {
            CollectionState::new(
                move || ordered.get(),
                RowSelection::new(walked.selection),
                |_| true,
                places.clone(),
                walked.on_activate,
            )
        });
        let table = Rc::new(Table {
            columns,
            labels,
            rows: ordered,
            places,
            grid,
            sort: setup.sort,
            on_sort_change: setup.on_sort_change,
            widths: setup.widths,
            row_height,
        });
        made = Some(table.clone());
        table.places.led_by(setup.handle, move |key: &K| {
            ordered.with(|rows| match rows.position(key) {
                Some(at) => Sought::Row(rows[at].built_under()),
                None => Sought::Gone,
            })
        });
        let header = header_row(&table)?;
        let body = match table.grid.is_some() {
            true => grid_body(&table)?,
            false => table_body(&table)?,
        };
        let content = Container::new(LayoutStyle::column(), children![header, body])?;
        match &table.grid {
            Some(_) => Ok(box_item(content)),
            None => {
                let label = setup.label;
                Ok(box_item(
                    content.role(Role::Table).a11y_label(move || label.get()),
                ))
            }
        }
    })?;
    let table = made.expect("a scroll area builds its content before it returns");

    let scroll = match &table.grid {
        Some(grid) => {
            let multiple = grid.selection().is_multiple();
            let (seeding, keys, cursor) = (table.clone(), table.clone(), table.clone());
            let host = scroll.layout_node();
            let scroll = scroll
                .stop(Role::Grid)
                .consumes_keys(move || grid_keys(multiple))
                .reserve_bar()
                .focus_ring(|| None)
                .on_focus(move |now| {
                    if now {
                        seeding.grid().seed_cursor();
                    }
                })
                .active_descendant(move || cursor.grid().cursor_control())
                .on_key(move |key: &Key| keys.on_key(key, use_direction_at(host)));
            let scroll = match grid.selection().is_multiple() {
                true => scroll.multiselectable(),
                false => scroll,
            };
            grid.set_keyboard(scroll.focus_id().map(KeyboardOn::Rows));
            scroll
        }
        None => scroll.reserve_bar(),
    };
    let label = setup.label;
    let scroll = match table.grid.is_some() {
        true => box_item(scroll.a11y_label(move || label.get())),
        false => box_item(scroll.stop_label(move || label.get())),
    };
    with_empty_state(
        size,
        scroll,
        move || ordered.with(|rows| rows.is_empty()),
        row_height,
        setup.empty.clone(),
    )
}

/// What a table's grid keeps on top of its role's keys: Home and End with Ctrl or Command, Shift or not, for the first and the last cell, and in a table choosing several rows A with the primary modifier alone held, which chooses every one.
fn grid_keys(multiple: bool) -> ConsumedKeys {
    corner_keys() | every_key(multiple)
}

/// The row on `line` of a table of `rows` rows under its header, as the table counts its lines: the header first.
fn line_place(line: usize, rows: usize) -> SetPosition {
    SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN.saturating_add(line as u32),
        size: NonZeroU32::MIN.saturating_add(rows as u32),
    }
}

/// Which of `columns` the rows are sorted by, and which way, while `sort` names one of them.
fn sorted_column(
    columns: &[Rc<ColumnDecl>],
    sort: Option<&TableSort>,
) -> Option<(usize, SortDirection)> {
    let sort = sort?;
    let index = columns.iter().position(|column| column.id == sort.column)?;
    Some((index, sort.direction))
}

/// The rows as the markup lists them, with what each one's cell in the sorted column sorts by, reading nothing of any other: equal while they would sort the same, so an edit that leaves the keys as they were sorts nothing again.
#[derive(Clone, PartialEq)]
struct Order<K: RowKey> {
    rows: Collection<Rc<TableLine<K>>>,
    by: Option<(Vec<SortKey>, SortDirection)>,
}

impl<K: RowKey> Order<K> {
    fn of(rows: Collection<Rc<TableLine<K>>>, column: Option<(usize, SortDirection)>) -> Self {
        let by = column.map(|(column, direction)| {
            let key = |row: &Rc<TableLine<K>>| row.sort_key(column);
            let none = || SortKey::Text(String::new());
            let keys = rows.iter().map(|row| key(row).unwrap_or_else(none));
            (keys.collect(), direction)
        });
        Self { rows, by }
    }

    /// The rows in that order, those that sort the same as they were listed.
    fn sorted(&self) -> Collection<Rc<TableLine<K>>> {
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

type Grid<K> = CollectionState<Rc<TableLine<K>>, GridCell<K>>;

struct Table<K: RowKey> {
    columns: Rc<[Rc<ColumnDecl>]>,
    /// What each column is called now, as the markup declares it: `columns` keeps the declarations the table was built from, whose labels go with the run of the markup that wrote them.
    labels: Memo<Vec<String>>,
    rows: Memo<Collection<Rc<TableLine<K>>>>,
    places: RowPlaces,
    /// The cursor, the selection and activation of a table its caller made a grid.
    grid: Option<Grid<K>>,
    sort: Binding<Option<TableSort>>,
    on_sort_change: Option<Handler<fn(TableSort)>>,
    widths: Binding<ColumnWidths>,
    /// The header's height, and the least a row stands at.
    row_height: f32,
}

impl<K: RowKey> Table<K> {
    fn grid(&self) -> &Grid<K> {
        self.grid
            .as_ref()
            .expect("only a grid is walked by a cursor")
    }

    /// The row the keys act on while the cursor rests on no row listed, subscribing the caller: the row the grid's state acts from, else the first. Kept built, so Enter always reaches it.
    fn acting_row(&self, rows: &Collection<Rc<TableLine<K>>>) -> Option<usize> {
        self.grid().at(rows).or_else(|| rows.first())
    }

    fn width(&self) -> usize {
        self.columns.len()
    }

    /// What the column at `index` is called, read as it changes.
    fn label_of(&self, index: usize) -> impl Fn() -> String + Copy + 'static {
        let labels = self.labels;
        move || labels.with(|labels| labels.get(index).cloned().unwrap_or_default())
    }

    fn size(&self) -> ControlSize {
        self.places.size()
    }

    /// How wide the column at `index` stands now: at the width it was resized to, never under its narrowest, else at its own.
    fn width_of(&self, index: usize) -> ColumnWidth {
        let column = &self.columns[index];
        match self.widths.with(|widths| widths.get(&column.id).copied()) {
            Some(width) => ColumnWidth::Fixed(width.max(column.min_width)),
            None => column.width,
        }
    }

    fn sorted_by(&self, column: &str) -> Option<SortDirection> {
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
    fn reach(&self, at: &GridCell<K>) {
        self.grid().reach(at);
        self.reveal_across(at);
    }

    /// Sorts the rows by `column`, ascending the first time and the other way each time after.
    fn sort_by(&self, column: usize) {
        let Some(column) = self.columns.get(column).filter(|column| column.sortable) else {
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
        if let Some(on_sort_change) = &self.on_sort_change {
            on_sort_change.run(sort);
        }
    }

    /// What a press on the cell `at` of a grid does: sorts by its column on the header, and anywhere else chooses its row as the modifiers held say, activating it on a double press.
    fn press(&self, at: &GridCell<K>, by: PressedBy) {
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

    fn on_key(&self, key: &Key, direction: Direction) -> bool {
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

/// A cell's box in the column at `index`, in the header or in a row: its width, its height, where its content sits across it, and the space from its edges. The rule between two columns is drawn half a handle's thickness inside the first, so a column's padding is measured from that rule rather than from where the boxes meet, and what it shows stands as far from the rule on either side.
fn cell_box<K: RowKey>(table: &Table<K>, index: usize, header: bool) -> LayoutStyle {
    let pad = TableTokens::current().pad_x(table.size());
    let rule_off = ResizableTokens::current().thickness() / 2.0;
    let style = LayoutStyle::row()
        .align(AlignItems::CENTER)
        .justify(match table.columns[index].align {
            Align::Start => JustifyContent::START,
            Align::Center => JustifyContent::CENTER,
            Align::End => JustifyContent::END,
        })
        .min_width(0.0)
        .pad_start(pad - if index > 0 { rule_off } else { 0.0 })
        .pad_end(
            pad + if index + 1 < table.width() {
                rule_off
            } else {
                0.0
            },
        );
    let style = match header {
        true => style.height(table.row_height),
        false => table.places.sized(style),
    };
    match table.width_of(index) {
        ColumnWidth::Fixed(width) => style.width(width).shrink(0.0),
        ColumnWidth::Flex(share) => style
            .grow(share)
            .shrink(1.0)
            .basis(0.0)
            .min_width(table.columns[index].min_width),
    }
}

/// The rule a column's header draws on its inline-end edge where the column is not resized from there, so the eye sees where one column ends and the next begins as it does at a resizable column's splitter: the same rule, drawn and not said, since a rule a reader heard would stand among the row's cells.
fn column_rule(size: ControlSize) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let thickness = ResizableTokens::current().thickness();
    let rule = StyledContainer::new(
        LayoutStyle::new()
            .width(ResizableTokens::current().rule_width())
            .grow(1.0),
        |_r| {
            RectStyle::default()
                .with_fill(ResizableTokens::current().rule())
                .with_radius(BorderRadius::all(BorderRadius::FULL))
        },
        Vec::new(),
    )?;
    let strip = Container::new(
        LayoutStyle::column()
            .align(AlignItems::CENTER)
            .width(thickness),
        vec![box_item(rule)],
    )?;
    column_edge(size, box_item(strip))
}

/// `edge` on the inline-end edge of a column's header, kept off its top and bottom so the rules between headers read as rules rather than walls.
fn column_edge(
    size: ControlSize,
    edge: Box<dyn LayoutItem>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let inset = shared::gap_sm(size);
    let placed = Container::new(
        LayoutStyle::row()
            .absolute()
            .inset_top(inset)
            .inset_bottom(inset)
            .inset_end(0.0),
        vec![edge],
    )?;
    Ok(box_item(placed))
}

/// A row's box, the header's included: `height` tall, or for `None` as tall as its tallest cell with every cell stretched to it. Its cells stop short of the lane the scroll area draws its vertical bar in, on the right in either direction, so the bar never covers the last column or takes the press meant for its splitter, and the row's wash still runs under it.
fn line_box(height: Option<f32>) -> LayoutStyle {
    let style = LayoutStyle::row()
        .shrink(0.0)
        .pad_right(ScrollbarStyle::default().width);
    match height {
        Some(height) => style.align(AlignItems::CENTER).height(height),
        None => style.align(AlignItems::STRETCH),
    }
}

/// `text` on one line, cut off where its cell ends.
fn cell_text(
    text: impl Fn() -> String + 'static,
    style: impl Fn(telar::TextStyle) -> telar::TextStyle + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = Text::declaring(
        text,
        LayoutStyle::new().shrink(1.0).min_width(0.0),
        move |t| style(t).with_text_wrap(TextWrap::NoWrap),
    )?;
    Ok(box_item(ClippedItem::new(box_item(text), Clip::both())))
}

/// `text` at the table's `size` on as many lines as its cell's width needs, each set across it as `align` says.
fn wrapped_text(
    size: ControlSize,
    text: impl Fn() -> String + 'static,
    align: Align,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let align = match align {
        Align::Start => TextAlign::Start,
        Align::Center => TextAlign::Center,
        Align::End => TextAlign::End,
    };
    let text = Text::declaring(
        text,
        LayoutStyle::new().grow(1.0).shrink(1.0).min_width(0.0),
        move |t| {
            shared::control_text(size, t, 1.0)
                .with_text_wrap(TextWrap::Wrap)
                .with_text_align(align)
        },
    )?;
    Ok(box_item(text))
}

/// The header: one cell naming each column, held at the top of the view while the rows scroll under it, on an opaque surface they cannot show through.
fn header_row<K: RowKey>(table: &Rc<Table<K>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let cells = (0..table.width())
        .map(|index| header_cell(table, index))
        .collect::<Result<Vec<_>, _>>()?;
    let height = table.row_height;
    let row_box = move || line_box(Some(height)).sticky().inset_top(0.0);
    let header = StyledContainer::new(
        row_box(),
        |_r| {
            RectStyle::default()
                .with_fill(shared::surface())
                .with_border(Border::per_side(
                    shared::border(),
                    0.0,
                    0.0,
                    shared::border_width(),
                    0.0,
                ))
        },
        cells,
    )?
    .styled_by(row_box)
    .role(Role::Row)
    .positioned_by({
        let rows = table.rows;
        move || line_place(0, rows.with(|rows| rows.len()))
    });
    Ok(box_item(header))
}

/// What a column's header shows: its label, and the mark of the way the rows are sorted by it while they are.
fn header_content<K: RowKey>(
    table: &Rc<Table<K>>,
    index: usize,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let column = &table.columns[index];
    let size = table.size();
    let label = cell_text(table.label_of(index), move |t| {
        shared::control_text(size, t, 1.0).with_font_weight(shared::strong_weight())
    })?;
    let mut content = vec![label];
    if column.sortable {
        let sorted = {
            let (table, id) = (table.clone(), column.id.clone());
            move || table.sorted_by(&id)
        };
        let shown = sorted.clone();
        content.push(shared::shown_while(
            move || shown().is_some(),
            LayoutStyle::row(),
            move || {
                let sorted = sorted.clone();
                let point = move || match sorted() {
                    Some(SortDirection::Descending) => shared::Mark::ChevronDown,
                    _ => shared::Mark::ChevronUp,
                };
                let mark = shared::drawn_mark(size, shared::MarkBeside::Control, point, |text| {
                    text.color
                })?;
                let spaced = Container::new(
                    LayoutStyle::row()
                        .align(AlignItems::CENTER)
                        .pad_start(shared::gap_sm(size)),
                    vec![mark],
                )?;
                Ok(box_item(spaced))
            },
        )?);
    }
    Ok(content)
}

/// A column's header, named by the column's label alone so a reader does not hear its splitter's name in it too: in a grid a cell the cursor rests on, in a table a cell holding the button that sorts by it where it is sortable.
fn header_cell<K: RowKey>(
    table: &Rc<Table<K>>,
    index: usize,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let column = &table.columns[index];
    let content = header_content(table, index)?;
    let mut content = match (&table.grid, column.sortable) {
        (None, true) => vec![sort_button(table, index, content)?],
        _ => content,
    };
    let laid = signal(None);
    if column.resizable {
        content.push(column_resizer(table, index, laid)?);
    } else if index + 1 < table.width() {
        content.push(column_rule(table.size())?);
    }
    let cell = match table.grid {
        Some(_) => {
            let at = GridCell {
                row: Line::Head,
                column: index,
            };
            presented_cell(table, at, index, Role::ColumnHeader, content)?
        }
        None => read_cell(table, index, true, Role::ColumnHeader, content)?,
    };
    laid.set(layout_signal(cell.layout_node()));
    let cell = cell.a11y_label(table.label_of(index));
    let cell = match column.sortable {
        true => {
            let (table, id) = (table.clone(), column.id.clone());
            cell.sorted(move || table.sorted_by(&id))
        }
        false => cell,
    };
    Ok(box_item(cell))
}

/// The button a sortable column's header holds in a table, named by the column's label: a press, Enter or Space sorts by the column, and again the other way.
fn sort_button<K: RowKey>(
    table: &Rc<Table<K>>,
    index: usize,
    content: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = table.label_of(index);
    let press = {
        let table = table.clone();
        move || table.sort_by(index)
    };
    let paint = |hovered: bool| {
        move |_r| {
            row_wash(
                TableTokens::current().radius(),
                &Reactive::default_to(|| Tone::Ink),
                RowState {
                    selected: false,
                    hovered,
                },
            )
        }
    };
    let button = StyledContainer::new(
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .min_width(0.0)
            .shrink(1.0),
        paint(false),
        content,
    )?
    .hover_style(paint(true))
    .stop(Role::Button)
    .on_press(move |_| press())
    .a11y_label(name);
    Ok(box_item(button))
}

/// The splitter on the inline-end edge of the header of the column at `index`, whose laid-out box is `laid`: what a drag or a key step resizes the column by. A canceled drag gives the widths back as they were before it, so a flexible column it took hold of flexes again.
fn column_resizer<K: RowKey>(
    table: &Rc<Table<K>>,
    index: usize,
    laid: RwSignal<Option<ReadSignal<Rect>>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let column = &table.columns[index];
    let id = column.id.clone();
    let edits = SizeEdit::new(table.widths, move |widths: &mut ColumnWidths, size| {
        widths.insert(id.clone(), size.width);
    });
    let name = table.label_of(index);
    let handle = resize_handle(
        ResizeHandleProps::props()
            .edge(ResizeEdge::End)
            .content_size(Reactive::of(move || {
                Size::new(laid.get().map_or(0.0, |rect| rect.get().width), 0.0)
            }))
            .edits(edits)
            .min(Size::new(column.min_width, 0.0))
            .divider(index + 1 < table.width())
            .label(Reactive::of(move || {
                strings::text_with(strings::RESIZE_COLUMN, &[("label", &name())])
            }))
            .build(),
    )?;
    column_edge(table.size(), handle)
}

/// A cell of a table, read rather than operated: announced as `role`, in the column at `index`.
fn read_cell<K: RowKey>(
    table: &Rc<Table<K>>,
    index: usize,
    header: bool,
    role: Role,
    content: Vec<Box<dyn LayoutItem>>,
) -> Result<StyledContainer, LayoutError> {
    let shape = {
        let table = table.clone();
        move || cell_box(&table, index, header)
    };
    let cell = StyledContainer::new(shape(), |_r| RectStyle::default(), content)?
        .styled_by(shape)
        .role(role);
    Ok(cell)
}

/// A cell of a grid the keyboard's cursor can rest on: announced as `role`, ringed while the cursor is on it, and pressed like the row it is in.
fn presented_cell<K: RowKey>(
    table: &Rc<Table<K>>,
    at: GridCell<K>,
    index: usize,
    role: Role,
    content: Vec<Box<dyn LayoutItem>>,
) -> Result<StyledContainer, LayoutError> {
    let shape = {
        let (table, header) = (table.clone(), at.row == Line::Head);
        move || cell_box(&table, index, header)
    };
    let paint = move |_r| {
        row_wash(
            TableTokens::current().radius(),
            &Reactive::default_to(|| Tone::Ink),
            RowState::default(),
        )
    };
    let cursor = {
        let (table, at) = (table.clone(), at.clone());
        move || table.grid().shows_cursor(&at).then(shared::focus_ring)
    };
    let press = {
        let (table, at) = (table.clone(), at.clone());
        move |press: Press| table.press(&at, press.by)
    };
    let double_press = {
        let (table, at) = (table.clone(), at.clone());
        move || table.grid().double_press(&at)
    };
    let reach = {
        let (table, at) = (table.clone(), at.clone());
        move || table.reach(&at)
    };
    let cell = StyledContainer::new(shape(), paint, content)?
        .styled_by(shape)
        .keyboard_cursor(cursor)
        .presented(role, reach)
        .on_press(press)
        .on_double_press(double_press);
    if let Some(focus_id) = cell.focus_id() {
        table.grid().built().track(at, focus_id);
    }
    Ok(cell)
}

/// Where the row `id` stands among the rows of `table` as they are ordered now, its header counted first: worked out again as the rows change, and heard by the row only where it moved or their number changed. A row no longer among them stays where it last stood.
fn place_of<K: RowKey>(table: &Table<K>, id: K) -> Memo<SetPosition> {
    let rows = table.rows;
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

/// What `row` says in the column at `index` now.
fn cell_said<K: RowKey>(row: &Rc<TableLine<K>>, index: usize) -> impl Fn() -> String + 'static {
    let row = Rc::clone(row);
    move || row.cell_text(index)
}

/// What the cell in the column at `index` of `row` draws: what its declaration holds, else its text, wrapped where the column wraps.
fn cell_content<K: RowKey>(
    table: &Table<K>,
    row: &Rc<TableLine<K>>,
    index: usize,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let size = table.size();
    let column = &table.columns[index];
    if let Some(content) = row.content(index) {
        return content.build();
    }
    let text = cell_said(row, index);
    let content = match column.wrap {
        true => wrapped_text(size, text, column.align)?,
        false => cell_text(text, move |t| shared::control_text(size, t, 1.0))?,
    };
    Ok(vec![content])
}

/// Names a cell whose declaration draws something of its own by its text, as a reader would otherwise hear whatever it draws.
fn named_by_text<K: RowKey>(
    cell: StyledContainer,
    row: &Rc<TableLine<K>>,
    index: usize,
) -> StyledContainer {
    match row.content(index) {
        Some(_) => cell.a11y_label(cell_said(row, index)),
        None => cell,
    }
}

/// The rows of a grid: only those on screen and the cursor's built.
fn grid_body<K: RowKey>(table: &Rc<Table<K>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let source = {
        let rows = table.rows;
        move || rows.with(|rows| rows.to_vec())
    };
    let cursor = {
        let table = table.clone();
        move || {
            let rows = table.grid().entries();
            Some(rows[table.acting_row(&rows)?].built_under())
        }
    };
    let body = {
        let table = table.clone();
        table.places.clone().list(
            Overscan::Rows(OVERSCAN),
            source,
            |row: &Rc<TableLine<K>>| row.built_under(),
            |_| None,
            move |row| grid_row(&table, &row.peek()),
            cursor,
        )?
    };
    Ok(box_item(body))
}

fn grid_row<K: RowKey>(
    table: &Rc<Table<K>>,
    row: &Rc<TableLine<K>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let id = row.id.clone();
    let cells = (0..table.width())
        .map(|index| {
            let at = GridCell {
                row: Line::Entry(id.clone()),
                column: index,
            };
            let content = cell_content(table, row, index)?;
            let cell = presented_cell(table, at, index, Role::GridCell, content)?;
            Ok(box_item(named_by_text(cell, row, index)))
        })
        .collect::<Result<Vec<_>, LayoutError>>()?;
    let paint = |hovered: bool| {
        let (table, id) = (table.clone(), id.clone());
        move |_r| {
            row_wash(
                TableTokens::current().radius(),
                &Reactive::default_to(|| Tone::Ink),
                RowState {
                    selected: table.grid().selection().is_selected(&id),
                    hovered,
                },
            )
        }
    };
    let selected = {
        let (table, id) = (table.clone(), id.clone());
        move || table.grid().selection().is_selected(&id)
    };
    let reach = {
        let (table, id) = (table.clone(), id.clone());
        move || {
            table.reach(&GridCell {
                row: Line::Entry(id.clone()),
                column: 0,
            })
        }
    };
    let place = place_of(table, id.clone());
    let height = (!table.places.is_measured()).then_some(table.row_height);
    let row_box = move || line_box(height);
    let built = StyledContainer::new(row_box(), paint(false), cells)?
        .styled_by(row_box)
        .hover_style(paint(true))
        .presented(Role::Row, reach)
        .positioned_by(move || place.get())
        .toggled(selected);
    Ok(box_item(built))
}

/// The rows of a table: every one of them built, each saying where it stands among them as they are ordered now.
fn table_body<K: RowKey>(table: &Rc<Table<K>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (rows, table) = (table.rows, table.clone());
    let body = table.places.clone().list(
        Overscan::All,
        move || rows.with(|rows| rows.to_vec()),
        |row: &Rc<TableLine<K>>| row.built_under(),
        |_| None,
        move |row| table_row_built(&table, &row.peek()),
        || None,
    )?;
    Ok(box_item(body))
}

fn table_row_built<K: RowKey>(
    table: &Rc<Table<K>>,
    row: &Rc<TableLine<K>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let cells = (0..table.width())
        .map(|index| {
            let content = cell_content(table, row, index)?;
            let cell = read_cell(table, index, false, Role::Cell, content)?;
            Ok(box_item(named_by_text(cell, row, index)))
        })
        .collect::<Result<Vec<_>, LayoutError>>()?;
    let place = place_of(table, row.id.clone());
    let height = (!table.places.is_measured()).then_some(table.row_height);
    let row_box = move || line_box(height);
    let built = StyledContainer::new(row_box(), |_r| RectStyle::default(), cells)?
        .styled_by(row_box)
        .role(Role::Row)
        .positioned_by(move || place.get());
    Ok(box_item(built))
}

#[cfg(test)]
#[path = "table.test.rs"]
mod tests;
