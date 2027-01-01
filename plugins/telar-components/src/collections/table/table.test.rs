use std::cell::RefCell;
use std::num::NonZeroU32;
use std::sync::Arc;

use telar::__markup::{MarkupCall, MarkupEach, MarkupFlow, markup};
use telar::testing::{Scoped, center, counted_press, lay_out, named, press, release, route};
use telar::{
    AccessNode, Children, ComponentList, Container, Delivery, Event, LayoutError, LayoutItem,
    LayoutScrollArea, LayoutStyle, PressCount, Rect, RwSignal, Text, box_item, focus::Role,
    relayout_if_dirty, signal,
};

use super::*;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::table::content::{
    CellProps, CellValue, MIN_COLUMN_WIDTH, RowContent, TableColumnProps, TableContent,
    TableRowProps, TableSink, cell, table_column, table_row as row_decl,
};
use crate::collections::table::table::{TableProps, table};
use crate::shared::selection::Selection;

/// A row of data: its key and the text of each cell, in the order of the columns.
type Row = (Arc<str>, Vec<String>);

/// The columns of a table of files, in the order a [`Row`] holds their cells.
const FILE_COLUMNS: [&str; 3] = ["name", "size", "kind"];

fn table_row<C: Into<String>>(id: impl Into<Arc<str>>, cells: impl IntoIterator<Item = C>) -> Row {
    (id.into(), cells.into_iter().map(Into::into).collect())
}

/// A column as a test writes it, made into the props its declaration takes each time the table lists it.
#[derive(Clone)]
struct Col {
    id: &'static str,
    label: &'static str,
    width: Option<ColumnWidth>,
    align: Align,
    sortable: bool,
    resizable: bool,
    movable: bool,
    pinnable: bool,
    narrowest: Option<f32>,
    wrap: bool,
    heads_rows: bool,
}

impl Col {
    fn new(id: &'static str, label: &'static str) -> Self {
        Self {
            id,
            label,
            width: None,
            align: Align::Start,
            sortable: false,
            resizable: false,
            movable: false,
            pinnable: false,
            narrowest: None,
            wrap: false,
            heads_rows: false,
        }
    }

    fn fixed(mut self, width: f32) -> Self {
        self.width = Some(ColumnWidth::Fixed(width));
        self
    }

    fn flex(mut self, share: f32) -> Self {
        self.width = Some(ColumnWidth::Flex(share));
        self
    }

    fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    fn movable(mut self) -> Self {
        self.movable = true;
        self
    }

    fn pinnable(mut self) -> Self {
        self.pinnable = true;
        self
    }

    fn narrowest(mut self, width: f32) -> Self {
        self.narrowest = Some(width);
        self
    }

    fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    fn heads_rows(mut self) -> Self {
        self.heads_rows = true;
        self
    }

    fn declare(&self, table: &mut TableSink<Arc<str>, &'static str>) -> Result<(), LayoutError> {
        let props = TableColumnProps::props()
            .key(self.id)
            .label(self.label)
            .align(self.align)
            .sortable(self.sortable)
            .resizable(self.resizable)
            .movable(self.movable)
            .pinnable(self.pinnable)
            .narrowest(self.narrowest.unwrap_or(MIN_COLUMN_WIDTH))
            .wrap(self.wrap)
            .heads_rows(self.heads_rows);
        match self.width {
            Some(ColumnWidth::Fixed(width)) => {
                MarkupCall::call(table, props.fixed(width).build(), table_column)
            }
            Some(ColumnWidth::Flex(share)) => {
                MarkupCall::call(table, props.flex(share).build(), table_column)
            }
            None => MarkupCall::call(table, props.build(), table_column),
        }
    }
}

/// What a table holds: `columns`, then a row for each of what `rows` reads, keyed by its key.
fn content(
    columns: Vec<Col>,
    rows: impl Fn() -> Vec<Row> + 'static,
) -> TableContent<Arc<str>, &'static str> {
    let rows: Rc<dyn Fn() -> Vec<Row>> = Rc::new(rows);
    let named: Vec<&'static str> = columns.iter().map(|column| column.id).collect();
    markup(move |table| {
        for column in &columns {
            column.declare(table)?;
        }
        let (rows, named) = (rows.clone(), named.clone());
        MarkupEach::each(
            table,
            move || rows(),
            |row: &Row| row.0.clone(),
            move |table, row| {
                let named = named.clone();
                let cells: RowContent<_, _> = markup(move |cells| {
                    for (at, &column) in named.iter().enumerate() {
                        let text = Reactive::of(move || row.with(|row| row.1[at].clone()));
                        let props = CellProps::props().column(column).text(text);
                        MarkupCall::call(cells, props.build(), cell)?;
                    }
                    Ok(())
                });
                MarkupCall::call(
                    table,
                    TableRowProps::props().children(cells).build(),
                    row_decl,
                )
            },
            0.0,
        )
    })
}

fn columns() -> Vec<Col> {
    vec![
        Col::new("name", "Name").sortable(true),
        Col::new("size", "Size")
            .fixed(80.0)
            .align(Align::End)
            .sortable(true),
        Col::new("kind", "Kind"),
    ]
}

fn files() -> Vec<Row> {
    vec![
        table_row("b", ["beta.txt", "12", "Text"]),
        table_row("a", ["Alpha.rs", "9", "Rust"]),
        table_row("c", ["gamma.png", "100", "Image"]),
    ]
}

fn many(count: usize) -> Vec<Row> {
    (0..count)
        .map(|i| {
            table_row(
                format!("r{i}"),
                [format!("Row {i}"), i.to_string(), "x".into()],
            )
        })
        .collect()
}

struct Mounted {
    tree: Scoped<ComponentList>,
    sort: RwSignal<Vec<TableSort<&'static str>>>,
    selected: RwSignal<Option<Arc<str>>>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Mounted {
    fn new(rows: Vec<Row>, height: f32) -> Self {
        Self::build(rows, height, true)
    }

    fn build(rows: Vec<Row>, height: f32, sort_rows: bool) -> Self {
        Self::mount(content(columns(), move || rows.clone()), height, sort_rows)
    }

    fn wrapping(rows: Vec<Row>, height: f32) -> Self {
        let mut columns = columns();
        columns[0] = columns[0].clone().wrap(true);
        let mut mounted = Self::mount(content(columns, move || rows.clone()), height, true);
        mounted.settle();
        mounted
    }

    fn mount(rows: TableContent<Arc<str>, &'static str>, height: f32, sort_rows: bool) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let sort = signal(Vec::new());
        let selected = signal(None);
        let log = Rc::new(RefCell::new(Vec::new()));
        let (sorted, chosen) = (log.clone(), log.clone());
        let tree = telar::testing::scoped(|| {
            let item = table(
                TableProps::props()
                    .children(rows)
                    .sort(sort)
                    .sort_rows(sort_rows)
                    .on_sort_change(move |sort| sorted.borrow_mut().push(sort_words(&sort)))
                    .selection(selected)
                    .on_activate(move |id| chosen.borrow_mut().push(format!("activate {id}")))
                    .label("Files")
                    .build(),
            )
            .unwrap();
            lay_out(item.layout_node(), 400.0, height);
            ComponentList::new(item)
        });
        let mut mounted = Self {
            tree,
            sort,
            selected,
            log,
        };
        mounted.settle();
        mounted
    }

    fn focused(rows: Vec<Row>, height: f32) -> Self {
        Self::focused_on(content(columns(), move || rows.clone()), height)
    }

    fn focused_on(rows: TableContent<Arc<str>, &'static str>, height: f32) -> Self {
        let mut mounted = Self::mount(rows, height, true);
        let grid = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::Grid)
            .expect("a grid");
        telar::focus::request(grid.id);
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn key(&mut self, key: NamedKey) {
        self.send(named(key));
    }

    fn read(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn of_role(&self, role: Role) -> Vec<AccessNode> {
        self.read()
            .into_iter()
            .filter(|node| node.role == role)
            .collect()
    }

    fn names(&self, role: Role) -> Vec<String> {
        self.of_role(role)
            .into_iter()
            .map(|node| node.name)
            .collect()
    }

    fn first_column(&self) -> Vec<String> {
        self.names(Role::GridCell).into_iter().step_by(3).collect()
    }

    fn header(&self, name: &str) -> AccessNode {
        self.of_role(Role::ColumnHeader)
            .into_iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("a `{name}` header"))
    }

    fn pointed(&self) -> Option<String> {
        let nodes = self.read();
        let grid = nodes.iter().find(|node| node.role == Role::Grid)?;
        let cell = grid.active_descendant?;
        nodes
            .iter()
            .find(|node| node.id == Some(cell))
            .map(|node| node.name.clone())
    }

    fn click(&mut self, rect: Rect) {
        let (x, y) = center(rect);
        self.send(press(x, y));
        self.send(release(x, y));
    }
}

fn cells_of(texts: Vec<String>) -> RowContent<Arc<str>, &'static str> {
    markup(move |cells| {
        for (column, text) in FILE_COLUMNS.into_iter().zip(&texts) {
            let props = CellProps::props().column(column).text(text.clone());
            MarkupCall::call(cells, props.build(), cell)?;
        }
        Ok(())
    })
}

/// A row stating its own key under an `if` inside a `for … key` loop comes and goes with what the `if` reads while the table is shown, beside the row the loop's key names, and the keyboard walks onto it while it is there and past where it stood once it is gone.
#[test]
fn a_keyed_row_under_an_if_inside_a_loop_comes_and_goes_with_what_it_reads() {
    let detailed = signal(false);
    let rows: TableContent<Arc<str>, &'static str> = markup(move |table| {
        for column in &columns() {
            column.declare(table)?;
        }
        MarkupEach::each(
            table,
            files,
            |row: &Row| row.0.clone(),
            move |rows, row| {
                let (id, texts) = row.peek();
                let name = texts[0].clone();
                MarkupCall::call(
                    rows,
                    TableRowProps::props().children(cells_of(texts)).build(),
                    row_decl,
                )?;
                MarkupFlow::branch(
                    rows,
                    move || (detailed.get(), ()),
                    move |rows, _| match detailed.get() {
                        true => {
                            let detail =
                                vec![format!("{name} details"), String::new(), String::new()];
                            let key: Arc<str> = format!("{id}/details").into();
                            MarkupCall::call(
                                rows,
                                TableRowProps::props()
                                    .key(key)
                                    .children(cells_of(detail))
                                    .build(),
                                row_decl,
                            )
                        }
                        false => Ok(()),
                    },
                )
            },
            0.0,
        )
    });
    let mut mounted = Mounted::mount(rows, 300.0, false);
    let grid = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Grid)
        .expect("a grid");
    telar::focus::request(grid.id);
    mounted.settle();
    assert_eq!(
        mounted.first_column(),
        ["beta.txt", "Alpha.rs", "gamma.png"]
    );

    detailed.set(true);
    mounted.settle();
    assert_eq!(
        mounted.first_column(),
        [
            "beta.txt",
            "beta.txt details",
            "Alpha.rs",
            "Alpha.rs details",
            "gamma.png",
            "gamma.png details"
        ],
        "each item's row under the `if` stands after the row its key names"
    );
    assert_eq!(mounted.pointed().as_deref(), Some("beta.txt"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("beta.txt details"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("Alpha.rs"));

    detailed.set(false);
    mounted.settle();
    assert_eq!(
        mounted.first_column(),
        ["beta.txt", "Alpha.rs", "gamma.png"]
    );
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Alpha.rs"),
        "the cursor stays on its row, named by its key"
    );
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("gamma.png"));
}

#[test]
fn a_table_is_a_named_grid_of_rows_under_its_column_headers() {
    let mounted = Mounted::new(files(), 300.0);
    let grid = mounted.of_role(Role::Grid);
    assert_eq!(grid.len(), 1);
    assert_eq!(grid[0].name, "Files");
    assert_eq!(mounted.names(Role::ColumnHeader), ["Name", "Size", "Kind"]);
    assert_eq!(
        mounted.of_role(Role::Row).len(),
        4,
        "the header row, then a row per row of data"
    );
    assert_eq!(
        mounted.first_column(),
        ["beta.txt", "Alpha.rs", "gamma.png"],
        "unsorted, the rows stand as given"
    );
}

/// What the rows are sorted by, as a test reads it: `sort name ascending, size descending`.
fn sort_words(sort: &[TableSort<&'static str>]) -> String {
    let columns = sort
        .iter()
        .map(|sort| format!("{} {}", sort.column, sort.direction.as_str()));
    format!("sort {}", Vec::from_iter(columns).join(", "))
}

#[test]
fn a_press_on_a_sortable_header_sorts_by_it_and_a_second_turns_it_round() {
    let mut mounted = Mounted::new(files(), 300.0);
    assert_eq!(mounted.header("Name").sort, None);
    mounted.click(mounted.header("Name").rect);
    assert_eq!(
        mounted.first_column(),
        ["Alpha.rs", "beta.txt", "gamma.png"]
    );
    assert_eq!(
        mounted.header("Name").sort,
        Some(SortDirection::Ascending),
        "a reader is told which way"
    );
    assert_eq!(mounted.header("Size").sort, None);
    mounted.click(mounted.header("Name").rect);
    assert_eq!(
        mounted.first_column(),
        ["gamma.png", "beta.txt", "Alpha.rs"]
    );
    assert_eq!(
        *mounted.log.borrow(),
        ["sort name ascending", "sort name descending"]
    );
}

#[test]
fn figures_sort_as_numbers() {
    let mut mounted = Mounted::new(files(), 300.0);
    mounted.click(mounted.header("Size").rect);
    assert_eq!(
        mounted.first_column(),
        ["Alpha.rs", "beta.txt", "gamma.png"],
        "9 before 12 before 100"
    );
}

#[test]
fn a_column_that_is_not_sortable_ignores_a_press() {
    let mut mounted = Mounted::new(files(), 300.0);
    mounted.click(mounted.header("Kind").rect);
    assert_eq!(mounted.sort.get(), []);
    assert!(mounted.log.borrow().is_empty());
}

#[test]
fn rows_the_application_orders_itself_are_shown_as_given() {
    let mut mounted = Mounted::build(files(), 300.0, false);
    mounted.click(mounted.header("Name").rect);
    assert_eq!(*mounted.log.borrow(), ["sort name ascending"]);
    assert_eq!(
        mounted.first_column(),
        ["beta.txt", "Alpha.rs", "gamma.png"]
    );
}

#[test]
fn the_arrows_walk_a_cursor_from_cell_to_cell_and_enter_chooses_its_row() {
    let mut mounted = Mounted::focused(files(), 300.0);
    assert_eq!(mounted.pointed().as_deref(), Some("beta.txt"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("12"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("9"));
    mounted.key(NamedKey::End);
    assert_eq!(mounted.pointed().as_deref(), Some("Rust"));
    mounted.key(NamedKey::Home);
    assert_eq!(mounted.pointed().as_deref(), Some("Alpha.rs"));
    assert_eq!(mounted.selected.get(), None, "walking chooses nothing");
    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.selected.get().as_deref(), Some("a"));
    assert_eq!(*mounted.log.borrow(), ["activate a"]);
    let chosen: Vec<bool> = mounted
        .of_role(Role::Row)
        .into_iter()
        .map(|row| row.toggled == Some(telar::Toggled::On))
        .collect();
    assert_eq!(
        chosen,
        [false, false, true, false],
        "the chosen row says so, under a header row that is never chosen"
    );
}

#[test]
fn up_from_the_first_row_reaches_the_header_where_enter_sorts() {
    let mut mounted = Mounted::focused(files(), 300.0);
    mounted.key(NamedKey::ArrowUp);
    assert_eq!(mounted.pointed().as_deref(), Some("Name"));
    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.header("Name").sort, Some(SortDirection::Ascending));
    assert_eq!(mounted.pointed().as_deref(), Some("Name"));
}

#[test]
fn only_a_screenful_of_thousands_of_rows_is_built_and_the_header_stays_on_top() {
    let mut mounted = Mounted::focused(many(5_000), 240.0);
    let row_height = TableTokens::current().row_height(ControlSize::Regular);
    let screenful = (240.0 / row_height).ceil() as usize + 1;
    let built = mounted.of_role(Role::Row).len();
    assert!(
        built <= screenful * 3,
        "{built} rows built for a view of {screenful}"
    );
    let top = mounted.header("Name").rect.y;
    mounted.key(NamedKey::PageDown);
    mounted.key(NamedKey::PageDown);
    mounted.key(NamedKey::PageDown);
    let page = ((240.0 - row_height) / row_height).floor() as usize;
    let expected = format!("Row {}", page * 3);
    assert_eq!(mounted.pointed().as_deref(), Some(expected.as_str()));
    assert_eq!(
        mounted.header("Name").rect.y,
        top,
        "the header is held at the top while the rows scroll"
    );
    let cursor = mounted
        .of_role(Role::GridCell)
        .into_iter()
        .find(|cell| cell.name == expected)
        .expect("the cursor's row is built");
    assert!(
        cursor.rect.y >= top + row_height - 0.5,
        "and the cursor's row is below it, not under it"
    );
    let ctrl = telar::ModifiersState {
        is_ctrl: true,
        ..Default::default()
    };
    mounted.send(Event::ModifiersChanged { modifiers: ctrl });
    mounted.send(telar::testing::key_with(Key::Named(NamedKey::End), ctrl));
    mounted.send(Event::ModifiersChanged {
        modifiers: Default::default(),
    });
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("x"),
        "the last cell of the last row"
    );
}

#[test]
fn the_corner_of_the_cursor_follows_the_role_until_the_tokens_name_one() {
    let radius = || TableTokens::current().radius();
    telar::set_theme(crate::test_support::TokensTheme::<TableTokens> {
        role: 7.0,
        tokens: None,
    });
    assert_eq!(radius(), 7.0);
    telar::set_theme(crate::test_support::TokensTheme {
        role: 7.0,
        tokens: Some(TableTokens {
            radius: Some(2.0),
            ..Default::default()
        }),
    });
    assert_eq!(radius(), 2.0);
}

/// Every row built says its index among all the grid's rows, the header first, so a reader counts the table rather than the screenful.
#[test]
fn each_row_built_says_its_index_among_all_the_rows() {
    let mut mounted = Mounted::focused(many(500), 240.0);
    let indexes = |mounted: &Mounted| -> Vec<Option<u32>> {
        mounted
            .of_role(Role::Row)
            .into_iter()
            .map(|row| row.position.map(|place| place.position.get()))
            .collect()
    };
    let sizes: Vec<Option<u32>> = mounted
        .of_role(Role::Row)
        .into_iter()
        .map(|row| row.position.map(|place| place.size.unwrap().get()))
        .collect();
    assert!(sizes.iter().all(|size| *size == Some(501)), "{sizes:?}");
    assert_eq!(
        indexes(&mounted)[..2],
        [Some(1), Some(2)],
        "the header row first, and the first row under it"
    );
    for _ in 0..100 {
        mounted.key(NamedKey::PageDown);
    }
    assert_eq!(indexes(&mounted).last(), Some(&Some(501)));
}

struct Grid {
    tree: Scoped<ComponentList>,
}

impl Grid {
    fn mount(props: TableProps<Arc<str>, &'static str>) -> Self {
        Self::mount_reading(Direction::Ltr, props)
    }

    fn mount_reading(direction: Direction, props: TableProps<Arc<str>, &'static str>) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_direction(direction);
        telar::testing::reset_keyboard();
        telar::focus::clear();
        crate::test_support::keyboard(telar::KeyboardConvention::Pc);
        let mut grid = Self {
            tree: telar::testing::scoped(|| {
                let item = table(props).unwrap();
                lay_out(item.layout_node(), 400.0, 300.0);
                ComponentList::new(item)
            }),
        };
        grid.settle();
        grid
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn holding(&mut self, modifiers: telar::ModifiersState, act: impl FnOnce(&mut Self)) {
        self.send(Event::ModifiersChanged { modifiers });
        act(self);
        self.send(Event::ModifiersChanged {
            modifiers: Default::default(),
        });
    }

    fn key(&mut self, key: Key, modifiers: telar::ModifiersState) {
        self.holding(modifiers, |grid| {
            grid.send(telar::testing::key_with(key, modifiers))
        });
    }

    fn read(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn find(&self, role: Role, name: &str) -> AccessNode {
        self.read()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("a {role:?} named `{name}`"))
    }

    fn names(&self, role: Role) -> Vec<String> {
        self.read()
            .into_iter()
            .filter(|node| node.role == role)
            .map(|node| node.name)
            .collect()
    }

    fn width_of(&self, header: &str) -> f32 {
        self.find(Role::ColumnHeader, header).rect.width
    }

    fn click(&mut self, role: Role, name: &str) {
        self.click_counted(role, name, PressCount::ONE);
    }

    /// A click on the node of `role` named `name`, its press counted as press `count` of a run.
    fn click_counted(&mut self, role: Role, name: &str, count: PressCount) {
        let (x, y) = center(self.find(role, name).rect);
        self.send(counted_press(x, y, count));
        self.send(release(x, y));
    }

    /// Two clicks on the node of `role` named `name`, the second press counted as the second of the run.
    fn double_click(&mut self, role: Role, name: &str) {
        self.click(role.clone(), name);
        self.click_counted(role, name, PressCount::TWO);
    }

    fn drag(&mut self, splitter: &str, by: f64) {
        let (x, y) = center(self.find(Role::Splitter, splitter).rect);
        for event in [
            press(x, y),
            telar::testing::moved(x + by, y),
            release(x + by, y),
        ] {
            self.send(event);
        }
    }

    fn focus(&mut self, role: Role) {
        let id = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == role)
            .unwrap_or_else(|| panic!("a {role:?}"))
            .id;
        telar::focus::request(id);
        self.settle();
    }

    fn focused(&self) -> Option<AccessNode> {
        self.read().into_iter().find(|node| node.focused)
    }

    fn chosen_rows(&self) -> Vec<bool> {
        self.read()
            .into_iter()
            .filter(|node| node.role == Role::Row)
            .map(|node| node.toggled == Some(telar::Toggled::On))
            .collect()
    }
}

fn shift() -> telar::ModifiersState {
    telar::ModifiersState {
        is_shift: true,
        ..Default::default()
    }
}

fn ctrl() -> telar::ModifiersState {
    telar::ModifiersState {
        is_ctrl: true,
        ..Default::default()
    }
}

fn plain() -> telar::ModifiersState {
    telar::ModifiersState::default()
}

fn resizable_columns() -> Vec<Col> {
    vec![
        Col::new("name", "Name")
            .flex(2.0)
            .sortable(true)
            .resizable(true)
            .narrowest(100.0),
        Col::new("size", "Size")
            .fixed(80.0)
            .align(Align::End)
            .resizable(true),
        Col::new("kind", "Kind"),
    ]
}

fn resizable(widths: RwSignal<ColumnWidths<&'static str>>) -> Grid {
    Grid::mount(
        TableProps::props()
            .children(content(resizable_columns(), files))
            .selection(signal(None))
            .widths(widths)
            .label("Files")
            .build(),
    )
}

/// A resizable column's header holds a splitter named for the column and reading its width and narrowest, and the header is still named by its column alone.
#[test]
fn a_resizable_column_s_header_holds_a_splitter_that_reads_its_width() {
    let grid = resizable(signal(ColumnWidths::new()));
    assert_eq!(
        grid.names(Role::Splitter),
        ["Resize Name column", "Resize Size column"],
        "a column that is not resizable has none"
    );
    assert_eq!(grid.names(Role::ColumnHeader), ["Name", "Size", "Kind"]);
    let size = grid.find(Role::Splitter, "Resize Size column");
    let value = size
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .expect("a splitter reads a value");
    assert_eq!((value.now(), value.min()), (80.0, MIN_COLUMN_WIDTH as f64));
    assert_eq!(size.orientation, Some(telar::Axis::Vertical));
    let name = grid.find(Role::Splitter, "Resize Name column");
    assert_eq!(
        name.value
            .as_ref()
            .and_then(telar::Value::reading)
            .map(|value| value.min()),
        Some(100.0)
    );
    assert_eq!(
        name.value
            .as_ref()
            .and_then(telar::Value::reading)
            .map(|value| value.now() as f32),
        Some(grid.width_of("Name"))
    );
}

/// A drag on a header's edge resizes its column and every cell under it, a flexible column it takes hold of stands fixed after, and the flexible columns left share what is left.
#[test]
fn dragging_a_header_s_edge_resizes_its_column_and_the_cells_under_it() {
    let widths = signal(ColumnWidths::new());
    let mut grid = resizable(widths);
    let (name, kind) = (grid.width_of("Name"), grid.width_of("Kind"));
    grid.drag("Resize Size column", 40.0);
    assert_eq!(grid.width_of("Size"), 120.0);
    assert_eq!(grid.find(Role::GridCell, "12").rect.width, 120.0);
    assert_eq!(widths.get().get("size").copied(), Some(120.0));
    assert!(
        (grid.width_of("Name") + grid.width_of("Kind") - (name + kind - 40.0)).abs() < 1.0,
        "the flexible columns give up the room"
    );

    let before = grid.width_of("Name");
    grid.drag("Resize Name column", -30.0);
    assert_eq!(grid.width_of("Name"), before - 30.0);
    assert_eq!(widths.get().get("name").copied(), Some(before - 30.0));
    assert!(
        (grid.width_of("Kind")
            - (400.0 - ScrollbarStyle::default().width - 120.0 - (before - 30.0)))
            .abs()
            < 1.0
    );
    grid.drag("Resize Name column", -500.0);
    assert_eq!(grid.width_of("Name"), 100.0, "never under its narrowest");
}

#[test]
fn escape_puts_a_drag_back_and_a_flexible_column_flexes_again() {
    let widths = signal(ColumnWidths::new());
    let mut grid = resizable(widths);
    let name = grid.width_of("Name");
    let (x, y) = center(grid.find(Role::Splitter, "Resize Name column").rect);
    grid.send(press(x, y));
    grid.send(telar::testing::moved(x - 40.0, y));
    assert_eq!(grid.width_of("Name"), name - 40.0);
    grid.send(named(NamedKey::Escape));
    assert_eq!(grid.width_of("Name"), name);
    assert!(widths.get().is_empty(), "{:?}", widths.get());
}

/// Each splitter is a Tab stop after the table's own, stepped by the arrows, and Home takes its column to its narrowest.
#[test]
fn a_focused_splitter_is_stepped_by_the_keys() {
    let widths = signal(ColumnWidths::new());
    let mut grid = resizable(widths);
    grid.focus(Role::Grid);
    telar::focus::focus_next();
    grid.settle();
    assert_eq!(
        grid.focused().map(|node| node.name).as_deref(),
        Some("Resize Name column")
    );
    let name = grid.width_of("Name");
    grid.key(Key::Named(NamedKey::ArrowRight), plain());
    assert_eq!(grid.width_of("Name"), name + 16.0);
    grid.key(Key::Named(NamedKey::Home), plain());
    assert_eq!(grid.width_of("Name"), 100.0);
    grid.key(Key::Named(NamedKey::ArrowLeft), plain());
    assert_eq!(widths.get().get("name").copied(), Some(100.0));
    telar::focus::focus_next();
    grid.settle();
    assert_eq!(
        grid.focused().map(|node| node.name).as_deref(),
        Some("Resize Size column")
    );
}

#[test]
fn bound_widths_lay_the_columns_out_and_hear_every_resize() {
    let widths = signal(ColumnWidths::from([("size", 150.0)]));
    let mut grid = resizable(widths);
    assert_eq!(grid.width_of("Size"), 150.0);
    widths.set(ColumnWidths::from([("size", 20.0)]));
    grid.settle();
    assert_eq!(
        grid.width_of("Size"),
        MIN_COLUMN_WIDTH,
        "a bound width under the narrowest stands at the narrowest"
    );
}

#[test]
fn on_resize_hears_the_widths_the_person_gives_and_not_the_app_s() {
    let widths = signal(ColumnWidths::new());
    let heard = Rc::new(RefCell::new(Vec::<ColumnWidths<&'static str>>::new()));
    let sink = heard.clone();
    let mut grid = Grid::mount(
        TableProps::props()
            .children(content(resizable_columns(), files))
            .selection(signal(None))
            .widths(widths)
            .on_widths_change(move |widths| sink.borrow_mut().push(widths))
            .label("Files")
            .build(),
    );
    grid.drag("Resize Size column", 40.0);
    assert_eq!(
        heard
            .borrow()
            .last()
            .and_then(|widths| widths.get("size").copied()),
        Some(120.0)
    );
    let (x, y) = center(grid.find(Role::Splitter, "Resize Size column").rect);
    grid.send(press(x, y));
    grid.send(telar::testing::moved(x + 20.0, y));
    assert_eq!(
        heard
            .borrow()
            .last()
            .and_then(|widths| widths.get("size").copied()),
        Some(140.0),
        "each step of a drag is heard"
    );
    grid.send(named(NamedKey::Escape));
    assert_eq!(
        heard
            .borrow()
            .last()
            .and_then(|widths| widths.get("size").copied()),
        Some(120.0),
        "Escape tells the widths put back"
    );
    let told = heard.borrow().len();
    widths.set(ColumnWidths::from([("size", 90.0)]));
    grid.settle();
    assert_eq!(
        heard.borrow().len(),
        told,
        "the app's own write is not heard"
    );
    grid.focus(Role::Grid);
    telar::focus::focus_next();
    telar::focus::focus_next();
    grid.settle();
    grid.key(Key::Named(NamedKey::ArrowRight), plain());
    assert_eq!(
        *heard.borrow().last().expect("a key step is heard"),
        ColumnWidths::from([("size", 106.0)])
    );
}

/// A table choosing many rows, bound to `rows` and `active`, writing down each row activated in `activated`.
struct Chosen {
    grid: Grid,
    rows: RwSignal<Vec<Arc<str>>>,
    active: RwSignal<Option<Arc<str>>>,
    activated: Rc<RefCell<Vec<String>>>,
}

fn several() -> Chosen {
    let (rows, active) = (signal(Vec::new()), signal(None));
    let activated = Rc::new(RefCell::new(Vec::new()));
    let sink = activated.clone();
    let grid = Grid::mount(
        TableProps::props()
            .children(content(columns(), files))
            .selection(Selection::Many {
                rows: rows.into(),
                active: Some(active.into()),
            })
            .on_activate(move |id| sink.borrow_mut().push(id.to_string()))
            .label("Files")
            .build(),
    );
    Chosen {
        grid,
        rows,
        active,
        activated,
    }
}

impl Chosen {
    fn chosen(&self) -> Vec<String> {
        let mut chosen: Vec<String> = self.rows.get().iter().map(|id| id.to_string()).collect();
        chosen.sort();
        chosen
    }

    fn active(&self) -> Option<String> {
        self.active.get().as_deref().map(str::to_string)
    }
}

#[test]
fn a_table_of_several_choices_is_multiselectable_and_each_row_says_if_it_is_chosen() {
    let mut table = several();
    let grid = table.grid.find(Role::Grid, "Files");
    assert!(grid.multiselectable);
    table.grid.click(Role::GridCell, "beta.txt");
    table
        .grid
        .holding(ctrl(), |grid| grid.click(Role::GridCell, "Image"));
    assert_eq!(table.chosen(), ["b", "c"]);
    assert_eq!(table.grid.chosen_rows(), [false, true, false, true]);
    assert_eq!(table.active().as_deref(), Some("c"), "the row pressed last");
    table
        .grid
        .holding(shift(), |grid| grid.click(Role::GridCell, "Alpha.rs"));
    assert_eq!(
        table.chosen(),
        ["a", "c"],
        "Shift runs from the active row to this one"
    );
    assert_eq!(table.active().as_deref(), Some("c"), "and leaves it active");
    assert!(table.activated.borrow().is_empty(), "pressing only chooses");
    drop(table);
    let single = Mounted::new(files(), 300.0);
    assert!(!single.of_role(Role::Grid)[0].multiselectable);
}

#[test]
fn a_finger_and_a_reader_put_a_row_of_several_in_or_take_it_out() {
    let mut table = several();
    let tap = |table: &mut Chosen, name: &str| {
        let (x, y) = center(table.grid.find(Role::GridCell, name).rect);
        for event in telar::testing::finger_tap(x, y) {
            table.grid.send(event);
        }
    };
    tap(&mut table, "beta.txt");
    tap(&mut table, "Image");
    assert_eq!(table.chosen(), ["b", "c"]);
    tap(&mut table, "beta.txt");
    assert_eq!(table.chosen(), ["c"]);

    let cell = table.grid.find(Role::GridCell, "beta.txt");
    table
        .grid
        .send(crate::test_support::activated_by_a_reader(&cell));
    assert_eq!(table.chosen(), ["b", "c"]);
    table.grid.click(Role::GridCell, "Alpha.rs");
    assert_eq!(table.chosen(), ["a"], "a mouse's press");
}

/// Control+click and Shift+click are the pointer's, the modifier held alone saying nothing about the keyboard: the rows chosen with them show no ring, and Shift+Tab, a key pressed with the modifier, brings it back.
#[test]
fn choosing_rows_with_a_modifier_held_shows_no_ring() {
    let mut table = several();
    let ring = || telar::focus::current().is_some_and(telar::focus::is_focus_visible);
    table.grid.click(Role::GridCell, "beta.txt");
    assert!(!ring(), "a click");
    table
        .grid
        .holding(ctrl(), |grid| grid.click(Role::GridCell, "Image"));
    assert!(!ring(), "Control+click");
    table
        .grid
        .holding(shift(), |grid| grid.click(Role::GridCell, "Alpha.rs"));
    assert!(!ring(), "Shift+click");
    assert_eq!(table.chosen(), ["a", "c"]);

    table.grid.key(Key::Named(NamedKey::Tab), shift());
    assert!(ring(), "Shift+Tab");
}

#[test]
fn enter_and_a_double_press_on_a_row_activate_it_and_the_header_never_is() {
    let mut table = several();
    table.grid.click(Role::GridCell, "Rust");
    table
        .grid
        .click_counted(Role::GridCell, "Alpha.rs", PressCount::TWO);
    assert!(
        table.activated.borrow().is_empty(),
        "a press on each of two cells of a row is no double press"
    );
    table.grid.double_click(Role::GridCell, "Alpha.rs");
    assert_eq!(*table.activated.borrow(), ["a"], "two presses on one cell");
    table.grid.double_click(Role::ColumnHeader, "Kind");
    assert_eq!(*table.activated.borrow(), ["a"]);
    table.grid.focus(Role::Grid);
    table.grid.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(*table.activated.borrow(), ["a"], "Enter on the header");
    table.grid.key(Key::Named(NamedKey::ArrowDown), plain());
    table.grid.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(*table.activated.borrow(), ["a", "b"]);
    assert_eq!(table.chosen(), ["b"]);
}

#[test]
fn space_toggles_shift_with_the_arrows_extends_and_ctrl_a_takes_every_row() {
    let mut table = several();
    table.grid.focus(Role::Grid);
    table.grid.key(Key::Named(NamedKey::Space), plain());
    assert_eq!(table.chosen(), ["b"]);
    table.grid.key(Key::Named(NamedKey::ArrowDown), shift());
    table.grid.key(Key::Named(NamedKey::ArrowDown), shift());
    assert_eq!(table.chosen(), ["a", "b", "c"]);
    table.grid.key(Key::Named(NamedKey::ArrowUp), shift());
    assert_eq!(table.chosen(), ["a", "b"]);
    table.grid.key(Key::Named(NamedKey::ArrowRight), plain());
    table.grid.key(Key::Named(NamedKey::Space), plain());
    assert_eq!(table.chosen(), ["b"], "Space took the cursor's row away");
    table.grid.key(Key::Char('a'), ctrl());
    assert_eq!(table.chosen(), ["a", "b", "c"]);
    table.grid.key(Key::Char('a'), ctrl());
    assert!(table.chosen().is_empty(), "and none once all are");
    table.grid.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(table.chosen(), ["a"], "Enter chooses the row on its own");
    table.grid.key(Key::Named(NamedKey::Home), ctrl());
    table.grid.key(Key::Named(NamedKey::Space), plain());
    assert_eq!(
        table.grid.find(Role::ColumnHeader, "Name").sort,
        Some(SortDirection::Ascending),
        "Space on a header still sorts"
    );
    assert_eq!(table.chosen(), ["a"]);
}

#[test]
fn an_empty_table_keeps_its_header_and_says_so_under_it_until_rows_arrive() {
    let rows = signal(Vec::<Row>::new());
    let mut grid = Grid::mount(
        TableProps::props()
            .children(content(columns(), move || rows.get()))
            .selection(signal(None))
            .label("Files")
            .build(),
    );
    assert_eq!(grid.names(Role::ColumnHeader), ["Name", "Size", "Kind"]);
    let header = grid.find(Role::ColumnHeader, "Name").rect;
    let message = grid.find(Role::Status, "Nothing to show");
    assert!(
        message.rect.y >= header.y + header.height,
        "under the header"
    );
    grid.focus(Role::Grid);
    grid.key(Key::Named(NamedKey::ArrowDown), plain());
    grid.key(Key::Named(NamedKey::Space), plain());
    rows.set(files());
    grid.settle();
    assert_eq!(
        said(&grid),
        ["Sorted by Name, ascending"],
        "the header sorts with no rows under it too"
    );
    assert_eq!(grid.names(Role::Row).len(), 4);
}

#[test]
fn an_empty_table_says_nothing_is_there_or_shows_its_empty_state() {
    let grid = Grid::mount(
        TableProps::props()
            .label("Files")
            .children(content(columns(), Vec::new))
            .build(),
    );
    assert_eq!(said(&grid), ["Nothing to show"]);
    drop(grid);
    let grid = Grid::mount(
        TableProps::props()
            .label("Files")
            .children(content(columns(), Vec::new))
            .empty(crate::EmptyContent::new(|| {
                crate::EmptyStateProps::props()
                    .title("No files yet")
                    .description("Drop files here")
                    .build()
            }))
            .build(),
    );
    assert_eq!(said(&grid), ["No files yet"]);
    assert_eq!(grid.names(Role::Label), ["Drop files here"]);
}

/// What the table's statuses say now: nothing from one that is silent.
fn said(grid: &Grid) -> Vec<String> {
    grid.names(Role::Status)
        .into_iter()
        .filter(|name| !name.is_empty())
        .collect()
}

fn wordy(count: usize) -> Vec<Row> {
    (0..count)
        .map(|i| {
            let name = match i % 3 {
                0 => format!("Row {i:03}"),
                _ => format!("Row {i:03} has a name long enough to run onto more lines than one"),
            };
            table_row(format!("r{i}"), [name, i.to_string(), "x".into()])
        })
        .collect()
}

fn long(count: usize) -> Vec<Row> {
    (0..count)
        .map(|i| {
            table_row(
                format!("r{i}"),
                [
                    format!("Row {i:03} has a name long enough to wrap"),
                    i.to_string(),
                    "x".into(),
                ],
            )
        })
        .collect()
}

fn assert_wholly_in(top: f32, bottom: f32, cell: Rect, what: &str) {
    assert!(
        cell.y >= top - 0.5 && cell.y + cell.height <= bottom + 0.5,
        "{what}: the cell at {}..{} is not wholly in the view between {top} and {bottom}",
        cell.y,
        cell.y + cell.height,
    );
}

impl Mounted {
    fn settled(&mut self) {
        for _ in 0..4 {
            self.settle();
        }
    }

    fn key_settled(&mut self, key: NamedKey) {
        self.key(key);
        self.settled();
    }

    /// The cell the cursor is on, found by the grid's active descendant since cells of a column can share a name.
    fn cursor_cell(&self) -> AccessNode {
        let nodes = self.read();
        let grid = nodes
            .iter()
            .find(|node| node.role == Role::Grid)
            .expect("a grid");
        let id = grid.active_descendant.expect("the cursor's cell is built");
        nodes
            .into_iter()
            .find(|node| node.id == Some(id))
            .expect("the active descendant is in the snapshot")
    }

    /// Where the rows show: under the header, down to the grid's bottom edge.
    fn rows_view(&self) -> (f32, f32) {
        let grid = self.of_role(Role::Grid).remove(0).rect;
        let header = self.header("Name").rect;
        (header.y + header.height, grid.y + grid.height)
    }

    fn assert_cursor_in_view(&self, what: &str) {
        let (top, bottom) = self.rows_view();
        assert_wholly_in(top, bottom, self.cursor_cell().rect, what);
    }
}

#[test]
fn a_wrapping_column_grows_its_row_to_hold_its_lines_and_the_header_keeps_its_height() {
    let mounted = Mounted::wrapping(wordy(12), 400.0);
    let row_height = TableTokens::current().row_height(ControlSize::Regular);
    assert_eq!(mounted.header("Name").rect.height, row_height);
    let rows = mounted.of_role(Role::Row);
    let cells = mounted.of_role(Role::GridCell);
    let body: Vec<_> = rows
        .iter()
        .filter(|row| row.position.map(|place| place.position.get()) != Some(1))
        .collect();
    assert_eq!(
        body[0].rect.height, row_height,
        "a row whose cells fit one line"
    );
    assert!(
        body[1].rect.height > row_height * 1.5,
        "a row with a wrapped cell is taller: {}",
        body[1].rect.height
    );
    let second: Vec<_> = cells.iter().skip(3).take(3).collect();
    assert!(
        second
            .iter()
            .all(|cell| (cell.rect.height - body[1].rect.height).abs() < 0.5),
        "every cell of the row stands as tall as it: {second:?}"
    );
    for pair in body.windows(2) {
        let (above, below) = (pair[0].rect, pair[1].rect);
        assert!(
            (above.y + above.height - below.y).abs() < 0.5,
            "each row starts where the one above it ends"
        );
    }
}

#[test]
fn a_wrapping_table_brings_the_cursor_s_cell_wholly_into_view_below_its_header() {
    let mut mounted = Mounted::wrapping(wordy(200), 240.0);
    let grid = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Grid)
        .expect("a grid");
    telar::focus::request(grid.id);
    mounted.settled();
    for step in 0..30 {
        mounted.key_settled(NamedKey::ArrowDown);
        mounted.assert_cursor_in_view(&format!("down {step}"));
    }
    let ctrl = telar::ModifiersState {
        is_ctrl: true,
        ..Default::default()
    };
    mounted.send(Event::ModifiersChanged { modifiers: ctrl });
    mounted.send(telar::testing::key_with(Key::Named(NamedKey::End), ctrl));
    mounted.send(Event::ModifiersChanged {
        modifiers: Default::default(),
    });
    mounted.settled();
    mounted.key_settled(NamedKey::Home);
    assert_eq!(mounted.cursor_cell().name, wordy(200)[199].1[0]);
    mounted.assert_cursor_in_view("the last row");
    let (_, bottom) = mounted.rows_view();
    let last = mounted.cursor_cell().rect;
    assert!(
        (last.y + last.height - bottom).abs() < 0.5,
        "brought in from above, it stops at the bottom edge"
    );
    for step in 0..12 {
        mounted.key_settled(NamedKey::ArrowUp);
        mounted.assert_cursor_in_view(&format!("up {step}"));
    }
    mounted.key_settled(NamedKey::PageUp);
    mounted.assert_cursor_in_view("a page up");
    let (top, _) = mounted.rows_view();
    assert!(
        (mounted.cursor_cell().rect.y - top).abs() < 0.5,
        "brought in from below, it stops just under the header, not behind it"
    );
}

#[test]
fn page_down_and_up_move_a_wrapping_table_by_the_rows_its_view_shows_whole() {
    let mut mounted = Mounted::wrapping(long(100), 240.0);
    let grid = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Grid)
        .expect("a grid");
    telar::focus::request(grid.id);
    mounted.settled();
    let tall = mounted.cursor_cell().rect.height;
    assert!(
        tall > TableTokens::current().row_height(ControlSize::Regular),
        "the rows wrap"
    );
    let (top, bottom) = mounted.rows_view();
    let page = mounted
        .of_role(Role::Row)
        .iter()
        .filter(|row| row.rect.y >= top - 0.5 && row.rect.y + row.rect.height <= bottom + 0.5)
        .count();
    let at = |i: usize| long(100)[i].1[0].to_string();
    mounted.key_settled(NamedKey::PageDown);
    assert_eq!(mounted.cursor_cell().name, at(page));
    mounted.assert_cursor_in_view("a page down");
    mounted.key_settled(NamedKey::PageDown);
    assert_eq!(mounted.cursor_cell().name, at(page * 2));
    mounted.key_settled(NamedKey::PageUp);
    assert_eq!(mounted.cursor_cell().name, at(page));
    mounted.assert_cursor_in_view("a page back up");
    mounted.key_settled(NamedKey::PageUp);
    mounted.key_settled(NamedKey::PageUp);
    assert_eq!(
        mounted.cursor_cell().name,
        "Name",
        "a page up from the first page reaches the header"
    );
}

#[test]
fn a_wrapping_table_s_rows_say_their_index_among_all_the_rows() {
    let mut mounted = Mounted::wrapping(wordy(300), 240.0);
    let grid = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Grid)
        .expect("a grid");
    telar::focus::request(grid.id);
    mounted.settled();
    for _ in 0..150 {
        mounted.key(NamedKey::PageDown);
    }
    mounted.settled();
    let places: Vec<Option<SetPosition>> = mounted
        .of_role(Role::Row)
        .into_iter()
        .map(|row| row.position)
        .collect();
    assert!(places.len() < 300, "only a screenful is built");
    assert_eq!(
        places
            .iter()
            .max_by_key(|place| place.map(|place| place.position.get())),
        Some(&Some(SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::new(301).unwrap(),
            size: NonZeroU32::new(301),
        }))
    );
}

#[test]
fn narrowing_a_wrapping_column_runs_its_cells_onto_more_lines() {
    let widths = signal(ColumnWidths::new());
    let mut columns = resizable_columns();
    columns[0] = columns[0].clone().wrap(true);
    let mut grid = Grid::mount(
        TableProps::props()
            .children(content(columns, || long(20)))
            .widths(widths)
            .selection(signal(Vec::<Arc<str>>::new()))
            .label("Files")
            .build(),
    );
    for _ in 0..4 {
        grid.settle();
    }
    let first = |grid: &Grid| {
        grid.read()
            .into_iter()
            .filter(|node| node.role == Role::Row)
            .nth(1)
            .expect("a row under the header")
            .rect
            .height
    };
    let before = first(&grid);
    widths.set(ColumnWidths::from([("name", 100.0)]));
    for _ in 0..4 {
        grid.settle();
    }
    assert!(
        first(&grid) > before,
        "{} is no taller than {before}",
        first(&grid)
    );
    grid.focus(Role::Grid);
    grid.key(Key::Named(NamedKey::Space), plain());
    grid.key(Key::Named(NamedKey::PageDown), shift());
    let chosen = grid
        .read()
        .into_iter()
        .filter(|node| node.role == Role::Row && node.toggled == Some(telar::Toggled::On))
        .count();
    assert!(
        chosen > 1,
        "Shift with Page Down chose a page of rows: {chosen}"
    );
}

#[test]
fn the_header_row_is_still_read_once_the_rows_have_scrolled_under_it() {
    let mut mounted = Mounted::focused(many(500), 240.0);
    for _ in 0..5 {
        mounted.key(NamedKey::PageDown);
    }
    let nodes = mounted.read();
    let header = nodes
        .iter()
        .position(|node| {
            node.role == Role::Row && node.position.is_some_and(|place| place.position.get() == 1)
        })
        .unwrap_or_else(|| {
            panic!(
                "the header row is read: {:?}",
                mounted
                    .of_role(Role::Row)
                    .iter()
                    .map(|row| row.position)
                    .collect::<Vec<_>>()
            )
        });
    assert_eq!(nodes[header].id, None, "the header row is no control");
    assert_eq!(
        nodes[header]
            .position
            .map(|place| place.size.unwrap().get()),
        Some(501)
    );
    let grid = nodes[header]
        .parent
        .expect("the header row sits in the grid");
    assert_eq!(nodes[grid].role, Role::Grid);
    let rows: Vec<usize> = (0..nodes.len())
        .filter(|&row| nodes[row].parent == Some(grid) && nodes[row].role == Role::Row)
        .collect();
    assert!(
        rows.len() > 1,
        "the rows built under it are in the grid too"
    );
    assert_eq!(
        rows[0],
        header,
        "the header row is read first, before the rows scrolled up under it: {:?}",
        rows.iter()
            .map(|&row| nodes[row].position)
            .collect::<Vec<_>>()
    );
    let after: Vec<(Role, &str)> = nodes[header + 1..header + 4]
        .iter()
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    assert_eq!(
        after,
        [
            (Role::ColumnHeader, "Name"),
            (Role::ColumnHeader, "Size"),
            (Role::ColumnHeader, "Kind"),
        ],
        "the headers it holds are read after it, by their own names"
    );
}

/// A reader steps into a table as a grid of rows, each holding its cells: the header row first with the column headers, then every row built with the cells across it.
#[test]
fn a_table_reads_as_a_grid_of_rows_that_hold_their_cells() {
    let mounted = Mounted::focused(many(3), 240.0);
    let nodes = mounted.read();
    let grid = nodes
        .iter()
        .position(|node| node.role == Role::Grid)
        .expect("the table is read as a grid");
    let held = |parent: usize| -> Vec<usize> {
        (0..nodes.len())
            .filter(|&child| nodes[child].parent == Some(parent))
            .collect()
    };
    let rows = held(grid);
    let places: Vec<(Role, Option<u32>)> = rows
        .iter()
        .map(|&row| {
            (
                nodes[row].role.clone(),
                nodes[row].position.map(|place| place.position.get()),
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            (Role::Row, Some(1)),
            (Role::Row, Some(2)),
            (Role::Row, Some(3)),
            (Role::Row, Some(4)),
        ]
    );
    let cells = |row: usize| -> Vec<(Role, &str)> {
        held(row)
            .into_iter()
            .map(|cell| (nodes[cell].role.clone(), nodes[cell].name.as_str()))
            .collect()
    };
    assert_eq!(
        cells(rows[0]),
        [
            (Role::ColumnHeader, "Name"),
            (Role::ColumnHeader, "Size"),
            (Role::ColumnHeader, "Kind"),
        ]
    );
    assert_eq!(
        cells(rows[2]),
        [
            (Role::GridCell, "Row 1"),
            (Role::GridCell, "1"),
            (Role::GridCell, "x"),
        ]
    );
}

/// The header and every row stand at the row height of the table's own size.
#[test]
fn the_rows_and_the_header_stand_at_the_table_s_size() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let grid = Grid::mount(
            TableProps::props()
                .children(content(columns(), files))
                .on_activate(|_| {})
                .label("Files")
                .size(size)
                .build(),
        );
        let wanted = crate::metrics::row_height(size);
        let rows = crate::test_support::drawn(Role::Row);
        assert!(rows.len() > 1, "{rows:?}");
        assert!(
            rows.iter().all(|row| row.height == wanted),
            "{size:?}: {rows:?}"
        );
        drop(grid);
    }
}

impl Mounted {
    /// Turns the wheel over the grid by `y` px, up for a positive `y`, leaving the cursor where it is.
    fn wheel(&mut self, y: f32) {
        let grid = self.of_role(Role::Grid).into_iter().next().expect("a grid");
        let (x, at) = center(grid.rect);
        self.send(Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y },
            x,
            y: at,
            delivery: Delivery::Direct,
        });
        telar::testing::settle_motion();
        for _ in 0..4 {
            self.settle();
        }
    }
}

/// The cursor sent to the last of five thousand rows, then the wheel turned back to the top without moving it: the cursor's row stays built, alone so far from the view, every cell of it there and its index among all the rows its own, so a reader is still pointed at the cell the cursor is on, in a table of fixed rows and in one whose rows are measured.
#[test]
fn a_reader_still_hears_the_cursor_s_cell_once_the_view_scrolls_far_from_it() {
    for wrap in [false, true] {
        let mut mounted = match wrap {
            false => Mounted::new(many(5_000), 240.0),
            true => Mounted::wrapping(many(5_000), 240.0),
        };
        let grid = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::Grid)
            .expect("a grid");
        telar::focus::request(grid.id);
        mounted.settle();
        let ctrl = telar::ModifiersState {
            is_ctrl: true,
            ..Default::default()
        };
        mounted.send(Event::ModifiersChanged { modifiers: ctrl });
        mounted.send(telar::testing::key_with(Key::Named(NamedKey::End), ctrl));
        mounted.send(Event::ModifiersChanged {
            modifiers: Default::default(),
        });
        mounted.key(NamedKey::Home);
        assert_eq!(
            mounted.pointed().as_deref(),
            Some("Row 4999"),
            "wrap {wrap}"
        );

        mounted.wheel(10_000_000.0);
        let first = mounted.first_column();
        assert_eq!(
            first.first().map(String::as_str),
            Some("Row 0"),
            "wrap {wrap}: the view is back at the top"
        );
        assert_eq!(
            mounted.pointed().as_deref(),
            Some("Row 4999"),
            "wrap {wrap}: the cursor's cell is still there to point a reader at"
        );
        assert_eq!(
            first.last().map(String::as_str),
            Some("Row 4999"),
            "wrap {wrap}: its row is built where it stands, after the rows on screen"
        );
        assert!(
            !first.iter().any(|name| name == "Row 4998"),
            "wrap {wrap}: none of the rows between are built"
        );
        let nodes = mounted.read();
        let (at, row) = nodes
            .iter()
            .enumerate()
            .rfind(|(_, node)| node.role == Role::Row)
            .expect("rows");
        assert_eq!(
            row.position
                .map(|place| (place.position.get(), place.size.unwrap().get())),
            Some((5_001, 5_001)),
            "wrap {wrap}: the kept row is the last line of the grid, the header counted"
        );
        let cells = nodes
            .iter()
            .filter(|node| node.parent == Some(at) && node.role == Role::GridCell)
            .count();
        assert_eq!(cells, 3, "wrap {wrap}: a cell for each column");
    }
}

/// A table its caller neither chooses rows of nor acts on is read rather than walked: a reader's own table commands move through it, so it is no Tab stop, its cells are read as the words they show, and every row is built.
#[test]
fn a_table_whose_rows_are_neither_chosen_nor_acted_on_is_read_as_a_table() {
    let mounted = Grid::mount(
        TableProps::props()
            .children(content(columns(), || many(80)))
            .label("Files")
            .build(),
    );
    let nodes = mounted.read();
    let table = nodes
        .iter()
        .find(|node| node.role == Role::Table)
        .expect("a table");
    assert_eq!(table.name, "Files");
    assert!(nodes.iter().all(|node| node.role != Role::Grid));
    assert_eq!(mounted.names(Role::ColumnHeader), ["Name", "Size", "Kind"]);
    assert_eq!(
        mounted.names(Role::Row).len(),
        81,
        "the header row, then every row, however far below the view"
    );
    assert_eq!(
        mounted.names(Role::Cell)[..3],
        ["Row 0", "0", "x"],
        "each cell read as its words, and no words read apart from it"
    );
    assert!(
        mounted.names(Role::Label).is_empty(),
        "{:?}",
        mounted.names(Role::Label)
    );
    assert!(nodes.iter().all(|node| node.role != Role::GridCell));
}

/// Each row of a table says where it stands among them as they are ordered now, the header first.
#[test]
fn a_table_s_rows_say_where_they_stand_as_they_are_ordered() {
    let mut table = Grid::mount(
        TableProps::props()
            .children(content(columns(), files))
            .label("Files")
            .build(),
    );
    let places = |table: &Grid| -> Vec<(String, u32)> {
        let nodes = table.read();
        nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.role == Role::Row)
            .filter_map(|(at, row)| {
                let first = nodes
                    .iter()
                    .find(|node| node.parent == Some(at) && node.role != Role::Splitter)?;
                Some((first.name.clone(), row.position?.position.get()))
            })
            .collect()
    };
    assert_eq!(
        places(&table),
        [
            ("Name".to_string(), 1),
            ("beta.txt".to_string(), 2),
            ("Alpha.rs".to_string(), 3),
            ("gamma.png".to_string(), 4),
        ]
    );
    table.click(Role::Button, "Name");
    let mut sorted = places(&table);
    sorted.sort_by_key(|(_, place)| *place);
    assert_eq!(
        sorted,
        [
            ("Name".to_string(), 1),
            ("Alpha.rs".to_string(), 2),
            ("beta.txt".to_string(), 3),
            ("gamma.png".to_string(), 4),
        ]
    );
}

/// A sortable column's header in a table holds a button named by the column, a Tab stop of its own, which sorts by it as a press, Enter or Space asks; the header says which way, and a column that is not sortable holds none.
#[test]
fn a_table_s_sortable_header_holds_a_button_that_sorts_by_its_column() {
    let sort = signal(Vec::new());
    let sorted = Rc::new(RefCell::new(Vec::new()));
    let heard = sorted.clone();
    let mut table = Grid::mount(
        TableProps::props()
            .children(content(columns(), files))
            .sort(sort)
            .on_sort_change(move |sort: Vec<TableSort<&'static str>>| {
                heard.borrow_mut().push(sort[0].direction)
            })
            .label("Files")
            .build(),
    );
    assert_eq!(table.names(Role::Button), ["Name", "Size"]);
    table.click(Role::Button, "Size");
    assert_eq!(
        table.find(Role::ColumnHeader, "Size").sort,
        Some(SortDirection::Ascending)
    );
    let size = |table: &Grid| -> Vec<String> {
        table
            .names(Role::Cell)
            .into_iter()
            .skip(1)
            .step_by(3)
            .collect()
    };
    assert_eq!(size(&table), ["9", "12", "100"], "figures sort as numbers");
    table.focus(Role::Button);
    assert_eq!(
        table.focused().map(|node| node.name).as_deref(),
        Some("Name"),
        "the first sortable header's button is the table's first stop"
    );
    telar::focus::focus_next();
    table.settle();
    table.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(size(&table), ["100", "12", "9"]);
    assert_eq!(
        *sorted.borrow(),
        [SortDirection::Ascending, SortDirection::Descending]
    );
}

/// A cell that draws something of its own is read by its text, which is also what its column sorts it by unless it states otherwise.
#[test]
fn a_cell_drawing_something_of_its_own_is_read_by_its_text_and_sorted_by_what_it_states() {
    let files: TableContent<Arc<str>, &'static str> = markup(|table| {
        let size = TableColumnProps::props()
            .key("size")
            .label("Size")
            .sortable(true)
            .build();
        MarkupCall::call(table, size, table_column)?;
        for (key, shown, bytes) in [("a", "1.2 MB", 1_200_000u32), ("b", "900 KB", 900_000)] {
            let cells: RowContent<_, _> = markup(move |cells| {
                let drawn = Children::one(move || {
                    let text =
                        Text::declaring(move || format!("[{shown}]"), LayoutStyle::new(), |t| t)?;
                    Ok(box_item(text))
                });
                let props = CellProps::props()
                    .column("size")
                    .text(shown)
                    .value(bytes)
                    .children(drawn)
                    .build();
                MarkupCall::call(cells, props, cell)
            });
            let row = TableRowProps::props()
                .key(Arc::from(key))
                .children(cells)
                .build();
            MarkupCall::call(table, row, row_decl)?;
        }
        Ok(())
    });
    let mut table = Grid::mount(TableProps::props().children(files).label("Files").build());
    assert_eq!(table.names(Role::Cell), ["1.2 MB", "900 KB"]);
    table.click(Role::Button, "Size");
    assert_eq!(table.names(Role::Cell), ["900 KB", "1.2 MB"]);
}

/// Widening a column never squeezes a flexible one below its narrowest: once none has room to give, the table scrolls sideways, and every column stays in it.
#[test]
fn widening_a_column_leaves_every_flexible_column_at_least_its_narrowest() {
    let widths = signal(ColumnWidths::new());
    let mut grid = resizable(widths);
    grid.drag("Resize Name column", 400.0);
    assert_eq!(grid.width_of("Kind"), MIN_COLUMN_WIDTH);
    assert_eq!(grid.width_of("Size"), 80.0);
    assert!(grid.width_of("Name") > 400.0, "{}", grid.width_of("Name"));
}

/// Every column's header but the last draws a rule on its inline-end edge at rest, the splitter's own where the column is resized from there, which a reader does not hear: the header row still holds its column headers alone, and the splitters inside them.
#[test]
fn a_rule_between_column_headers_is_drawn_and_not_read() {
    let grid = resizable(signal(ColumnWidths::new()));
    let nodes = grid.read();
    let header = nodes
        .iter()
        .position(|node| node.role == Role::Row)
        .expect("the header row");
    let held: Vec<Role> = nodes
        .iter()
        .filter(|node| node.parent == Some(header))
        .map(|node| node.role.clone())
        .collect();
    assert_eq!(
        held,
        [Role::ColumnHeader, Role::ColumnHeader, Role::ColumnHeader]
    );
    let rules = grid
        .tree
        .commands()
        .iter()
        .filter(|command| match command {
            telar::DrawCommand::Rect { rect, style } => {
                let tokens = crate::ResizableTokens::current();
                (rect.width - tokens.rule_width()).abs() < 0.01
                    && style.fill == Some(tokens.rule().into())
            }
            _ => false,
        })
        .count();
    assert_eq!(
        rules, 2,
        "a rule after Name and after Size, none after Kind"
    );
}

/// The words on either side of a rule between two columns stand as far from it, whichever way each column sets them: the rule, not where the cells' boxes meet, is where one column ends.
#[test]
fn the_words_on_either_side_of_a_rule_stand_as_far_from_it() {
    let grid = resizable(signal(ColumnWidths::new()));
    let rule_paint = Some(crate::ResizableTokens::current().rule().into());
    let (mut words, mut rules) = (Vec::new(), Vec::new());
    telar::backend::for_each_with_matrix(&grid.tree.commands(), |command, matrix| match command {
        telar::DrawCommand::Text { text, rect, .. } => words.push((
            text.to_string(),
            telar::backend::transform_clip_rect(matrix, *rect),
        )),
        telar::DrawCommand::Rect { rect, style } if style.fill == rule_paint => {
            rules.push(telar::backend::transform_clip_rect(matrix, *rect))
        }
        _ => {}
    });
    let drawn = |name: &str| {
        words
            .iter()
            .find(|(text, _)| text == name)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("`{name}` is drawn"))
    };
    let (size, kind) = (drawn("Size"), drawn("Kind"));
    let rule = rules
        .iter()
        .find(|rule| rule.x > size.x + size.width && rule.x < kind.x)
        .unwrap_or_else(|| panic!("a rule between Size and Kind: {rules:?}"));
    let middle = rule.x + rule.width / 2.0;
    let before = middle - (size.x + size.width);
    let after = kind.x - middle;
    assert!(
        (before - after).abs() < 0.5,
        "{before} before the rule, {after} after it"
    );
}

/// What `on_change` was run with, call by call, by each row's key.
type Changes = Rc<RefCell<Vec<Vec<String>>>>;

fn hearing(heard: &Changes) -> impl Fn(Vec<Arc<str>>) + 'static {
    let heard = Rc::clone(heard);
    move |rows| {
        let rows = rows.iter().map(|id| id.to_string()).collect();
        heard.borrow_mut().push(rows);
    }
}

#[test]
fn a_table_gives_back_every_signal_of_the_rows_that_go() {
    crate::test_support::fresh_layout_runtime();
    let source = signal(files());
    let declared = content(columns(), move || source.get());
    let mounted = RefCell::new(Mounted::mount(declared, 300.0, true));
    let held: [_; 3] = crate::test_support::held_each_round(|| {
        source.set(many(40));
        mounted.borrow_mut().settle();
        source.set(files());
        mounted.borrow_mut().settle();
    });
    assert_eq!(held[0], held[2], "{held:?}");
}

/// A table handed `on_change` alone is a grid choosing one row of its own, and each row the person chooses is reported with the rows chosen after it; bound to several, they are reported in the order chosen, and the app writing them reports nothing.
#[test]
fn on_change_hears_the_rows_the_person_chooses_and_not_the_app() {
    let heard = Changes::default();
    let mut grid = Grid::mount(
        TableProps::props()
            .children(content(columns(), files))
            .on_change(hearing(&heard))
            .label("Files")
            .build(),
    );
    grid.find(Role::Grid, "Files");
    grid.click(Role::GridCell, "beta.txt");
    grid.click(Role::GridCell, "beta.txt");
    grid.click(Role::GridCell, "Image");
    assert_eq!(*heard.borrow(), [vec!["b"], vec!["c"]]);
    drop(grid);

    let heard = Changes::default();
    let rows = signal(Vec::<Arc<str>>::new());
    let mut grid = Grid::mount(
        TableProps::props()
            .children(content(columns(), files))
            .selection(rows)
            .on_change(hearing(&heard))
            .label("Files")
            .build(),
    );
    grid.click(Role::GridCell, "Image");
    grid.holding(ctrl(), |grid| grid.click(Role::GridCell, "beta.txt"));
    assert_eq!(*heard.borrow(), [vec!["c"], vec!["c", "b"]]);
    rows.set(vec![Arc::from("a")]);
    grid.settle();
    assert_eq!(grid.chosen_rows(), [false, false, true, false]);
    assert_eq!(
        heard.borrow().len(),
        2,
        "the app's write is no change of the person's"
    );
}

/// What each row of a table says of itself, its first cell and its place among the rows and out of how many, the header first and in the order of the places.
fn placed(table: &Grid) -> Vec<(String, u32, u32)> {
    let nodes = table.read();
    let mut placed: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.role == Role::Row)
        .filter_map(|(at, row)| {
            let first = nodes
                .iter()
                .find(|node| node.parent == Some(at) && node.role != Role::Splitter)?;
            let place = row.position?;
            Some((
                first.name.clone(),
                place.position.get(),
                place.size.unwrap().get(),
            ))
        })
        .collect();
    placed.sort_by_key(|(_, place, _)| *place);
    placed
}

/// A table over `rows` sorted by `sort`, walked as a grid or only read.
fn over(
    rows: RwSignal<Vec<Row>>,
    sort: RwSignal<Vec<TableSort<&'static str>>>,
    walked: bool,
) -> TableProps<Arc<str>, &'static str> {
    let props = TableProps::props()
        .children(content(columns(), move || rows.get()))
        .sort(sort)
        .label("Files");
    match walked {
        true => props.on_activate(|_| ()).build(),
        false => props.build(),
    }
}

/// A cell whose text changes says the new one where it stands, in a table read and in one walked as a grid.
#[test]
fn a_text_changed_under_its_row_s_key_is_said_where_it_stands() {
    for walked in [false, true] {
        let rows = signal(files());
        let mut table = Grid::mount(over(rows, signal(Vec::new()), walked));
        let role = if walked { Role::GridCell } else { Role::Cell };
        rows.update(|rows| rows[1].1[2] = "Source".into());
        table.settle();
        assert_eq!(
            table.names(role),
            [
                "beta.txt",
                "12",
                "Text",
                "Alpha.rs",
                "9",
                "Source",
                "gamma.png",
                "100",
                "Image"
            ],
            "walked as a grid: {walked}"
        );
    }
}

/// Markup of a table that reads something itself runs again as that changes, and the header goes on by what it declares then: the label written before went with its own run.
#[test]
fn a_column_the_markup_labels_anew_is_named_so_in_the_header() {
    for walked in [false, true] {
        let label = signal("Name");
        let content = markup(move |table: &mut TableSink<Arc<str>, &'static str>| {
            Col::new("name", label.get())
                .sortable(true)
                .resizable(true)
                .declare(table)
        });
        let mut props = over(signal(files()), signal(Vec::new()), walked);
        props.children = content;
        let mut table = Grid::mount(props);
        assert_eq!(table.names(Role::ColumnHeader), ["Name"]);

        label.set("Title");
        table.settle();
        assert_eq!(table.names(Role::ColumnHeader), ["Title"]);
        assert_eq!(table.names(Role::Splitter), ["Resize Title column"]);
    }
}

/// Every row says how many there are once one is added, in a table read and in one walked as a grid.
#[test]
fn every_row_says_the_new_count_once_one_is_added() {
    for walked in [false, true] {
        let rows = signal(files());
        let mut table = Grid::mount(over(rows, signal(Vec::new()), walked));
        rows.update(|rows| rows.insert(0, table_row("d", ["delta.md", "3", "Text"])));
        table.settle();
        let says = |name: &str, place| (name.to_string(), place, 5);
        assert_eq!(
            placed(&table),
            [
                says("Name", 1),
                says("delta.md", 2),
                says("beta.txt", 3),
                says("Alpha.rs", 4),
                says("gamma.png", 5),
            ],
            "walked as a grid: {walked}"
        );
    }
}

/// An edit in the column the rows are sorted by takes its row to where the new text puts it, in a table read and in one walked as a grid.
#[test]
fn an_edit_in_the_sorted_column_moves_its_row() {
    for walked in [false, true] {
        let rows = signal(files());
        let sort = signal(vec![TableSort {
            column: "size",
            direction: SortDirection::Ascending,
        }]);
        let mut table = Grid::mount(over(rows, sort, walked));
        let order = |table: &Grid| -> Vec<String> {
            placed(table)
                .into_iter()
                .skip(1)
                .map(|(name, ..)| name)
                .collect()
        };
        assert_eq!(order(&table), ["Alpha.rs", "beta.txt", "gamma.png"]);
        rows.update(|rows| rows[2].1[1] = "10".into());
        table.settle();
        assert_eq!(
            order(&table),
            ["Alpha.rs", "gamma.png", "beta.txt"],
            "walked as a grid: {walked}"
        );
    }
}

/// An edit in a column the rows are not sorted by reads no cell of the one they are.
#[test]
fn an_edit_in_another_column_sorts_nothing_again() {
    let name = signal(String::from("One"));
    let asked = Rc::new(std::cell::Cell::new(0));
    let counted = asked.clone();
    let rows: TableContent<Arc<str>, &'static str> = markup(move |table| {
        for column in ["name", "size"] {
            Col::new(column, column).sortable(true).declare(table)?;
        }
        for (key, bytes) in [("a", 2u32), ("b", 1)] {
            let asked = counted.clone();
            let cells: RowContent<_, _> = markup(move |cells| {
                let named = match key {
                    "a" => Reactive::of(move || name.get()),
                    _ => Reactive::constant(String::from("Two")),
                };
                let named = CellProps::props().column("name").text(named);
                MarkupCall::call(cells, named.build(), cell)?;
                let asked = asked.clone();
                let sort = Reactive::of(move || {
                    asked.set(asked.get() + 1);
                    CellValue::from(bytes)
                });
                let said = format!("{bytes} B");
                let sized = CellProps::props().column("size").text(said).value(sort);
                MarkupCall::call(cells, sized.build(), cell)
            });
            let row = TableRowProps::props().key(Arc::from(key)).children(cells);
            MarkupCall::call(table, row.build(), row_decl)?;
        }
        Ok(())
    });
    let sort = signal(vec![TableSort {
        column: "size",
        direction: SortDirection::Ascending,
    }]);
    let mut table = Grid::mount(
        TableProps::props()
            .children(rows)
            .sort(sort)
            .label("Files")
            .build(),
    );
    assert_eq!(table.names(Role::Cell), ["Two", "1 B", "One", "2 B"]);
    let before = asked.get();
    name.set("Uno".into());
    table.settle();
    assert_eq!(table.names(Role::Cell), ["Two", "1 B", "Uno", "2 B"]);
    assert_eq!(
        asked.get(),
        before,
        "what the sorted column sorts by is read again"
    );
}

/// A cell holding a field keeps what is typed in it, and the keyboard, while the cell's own text changes.
#[test]
fn a_cell_drawing_a_field_keeps_what_is_typed_while_its_text_changes() {
    let named = signal(String::from("Note"));
    let rows: TableContent<Arc<str>, &'static str> = markup(move |table| {
        Col::new("note", "Note").declare(table)?;
        let cells: RowContent<_, _> = markup(move |cells| {
            let field = Children::one(move || {
                crate::text_input(
                    crate::TextInputProps::props()
                        .value(signal(String::new()))
                        .label("Draft")
                        .build(),
                )
            });
            let props = CellProps::props()
                .column("note")
                .text(Reactive::of(move || named.get()))
                .children(field);
            MarkupCall::call(cells, props.build(), cell)
        });
        let row = TableRowProps::props().key(Arc::from("a")).children(cells);
        MarkupCall::call(table, row.build(), row_decl)
    });
    let mut table = Grid::mount(TableProps::props().children(rows).label("Files").build());
    table.focus(Role::TextInput);
    for letter in ['h', 'i'] {
        table.key(Key::Char(letter), plain());
    }
    named.set("Renamed".into());
    table.settle();
    assert_eq!(table.names(Role::Cell), ["Renamed"]);
    let field = table.find(Role::TextInput, "Draft");
    assert_eq!(field.value, Some(telar::Value::Text("hi".into())));
    assert!(field.focused, "the keyboard stays in the field");
}

#[test]
fn a_table_the_page_has_scrolled_past_still_has_every_row_for_a_reader() {
    crate::test_support::fresh_layout_runtime();
    let page = telar::testing::scoped(|| {
        let style = LayoutStyle::new().width(400.0).height(200.0);
        let page = LayoutScrollArea::new_with(style, |_| {
            let above = Container::new(LayoutStyle::new().height(2000.0).shrink(0.0), Vec::new())?;
            let rows = many(30);
            let files = table(
                TableProps::props()
                    .children(content(columns(), move || rows.clone()))
                    .label("Files")
                    .build(),
            )?;
            Ok(box_item(Container::new(
                LayoutStyle::column(),
                vec![box_item(above), files],
            )?))
        })
        .unwrap();
        lay_out(page.layout_node(), 400.0, 200.0);
        ComponentList::new(box_item(page))
    });
    for _ in 0..2 {
        relayout_if_dirty();
        let _ = page.commands();
    }

    let heard = telar::inspect::snapshot(&page.commands());
    let rows = heard.iter().filter(|node| node.role == Role::Row).count();
    assert_eq!(rows, 31, "the header and every row");
}

/// A table of files whose columns are those `shown` names, in that order, each row holding a cell for every column there is.
fn arranged(
    shown: RwSignal<Vec<&'static str>>,
    rows: impl Fn() -> Vec<Row> + 'static,
) -> TableContent<Arc<str>, &'static str> {
    arranged_from(columns(), shown, rows)
}

/// [`arranged`], its columns taken from `all`.
fn arranged_from(
    all: Vec<Col>,
    shown: RwSignal<Vec<&'static str>>,
    rows: impl Fn() -> Vec<Row> + 'static,
) -> TableContent<Arc<str>, &'static str> {
    let all = Rc::new(all);
    let rows: Rc<dyn Fn() -> Vec<Row>> = Rc::new(rows);
    markup(move |table| {
        let all = Rc::clone(&all);
        MarkupFlow::branch(
            table,
            move || (shown.get(), ()),
            move |table, _| {
                for id in shown.peek() {
                    let column = all.iter().find(|column| column.id == id);
                    column.expect("a column of files").declare(table)?;
                }
                Ok(())
            },
        )?;
        let rows = Rc::clone(&rows);
        MarkupEach::each(
            table,
            move || rows(),
            |row: &Row| row.0.clone(),
            |rows, row| {
                let props = TableRowProps::props().children(cells_of(row.peek().1));
                MarkupCall::call(rows, props.build(), row_decl)
            },
            0.0,
        )
    })
}

/// What each row of a table shows, by the header each cell stands under.
fn under_headers(nodes: &[AccessNode], cell: Role) -> Vec<Vec<(String, String)>> {
    let headers: Vec<&AccessNode> = nodes
        .iter()
        .filter(|node| node.role == Role::ColumnHeader)
        .collect();
    let of_row = |at: usize| {
        let cells = nodes
            .iter()
            .filter(|node| node.parent == Some(at) && node.role == cell);
        let mut shown: Vec<(String, String)> = Vec::new();
        for node in cells.filter(|node| !node.name.is_empty()) {
            let header = headers.iter().find(|header| {
                (header.rect.x, header.rect.width) == (node.rect.x, node.rect.width)
            });
            let header = header.unwrap_or_else(|| panic!("`{}` is under no header", node.name));
            shown.push((header.name.clone(), node.name.clone()));
        }
        shown
    };
    let rows = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.role == Role::Row);
    rows.skip(1).map(|(at, _)| of_row(at)).collect()
}

fn named_cells(cells: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |&(header, said): &(&str, &str)| (header.to_string(), said.to_string());
    cells.iter().map(owned).collect()
}

/// A column that goes takes its own cells with it and no other's, whichever it is, though every row still declares one for it.
#[test]
fn hiding_a_column_leaves_every_other_cell_under_its_own_header() {
    let labels = ["Name", "Size", "Kind"];
    for walked in [false, true] {
        for hidden in 0..FILE_COLUMNS.len() {
            let shown = signal(FILE_COLUMNS.to_vec());
            let mut props = over(signal(files()), signal(Vec::new()), walked);
            props.children = arranged(shown, files);
            let mut table = Grid::mount(props);
            shown.update(|shown| {
                shown.remove(hidden);
            });
            table.settle();
            let role = if walked { Role::GridCell } else { Role::Cell };
            let expected: Vec<_> = files()
                .iter()
                .map(|(_, texts)| {
                    let mut cells: Vec<(&str, &str)> = labels
                        .into_iter()
                        .zip(texts.iter().map(String::as_str))
                        .collect();
                    cells.remove(hidden);
                    named_cells(&cells)
                })
                .collect();
            assert_eq!(
                under_headers(&table.read(), role),
                expected,
                "without `{}`, walked as a grid: {walked}",
                labels[hidden]
            );
        }
    }
}

/// A cell stands under the column it names, wherever its row writes it; a column no cell names is blank there, and a cell under an `if` comes and goes alone.
#[test]
fn a_cell_stands_under_the_column_it_names() {
    let sized = signal(false);
    let rows: TableContent<Arc<str>, &'static str> = markup(move |table| {
        for column in &columns() {
            column.declare(table)?;
        }
        let cells: RowContent<_, _> = markup(move |cells| {
            let said =
                |column, text: &'static str| CellProps::props().column(column).text(text).build();
            MarkupCall::call(cells, said("kind", "Text"), cell)?;
            MarkupFlow::branch(
                cells,
                move || (sized.get(), ()),
                move |cells, _| match sized.peek() {
                    true => MarkupCall::call(cells, said("size", "12"), cell),
                    false => Ok(()),
                },
            )?;
            MarkupCall::call(cells, said("name", "beta.txt"), cell)
        });
        let row = TableRowProps::props().key(Arc::from("a")).children(cells);
        MarkupCall::call(table, row.build(), row_decl)
    });
    let mut table = Grid::mount(TableProps::props().children(rows).label("Files").build());
    let shown = |table: &Grid| under_headers(&table.read(), Role::Cell);
    let without = [named_cells(&[("Name", "beta.txt"), ("Kind", "Text")])];
    assert_eq!(shown(&table), without);
    sized.set(true);
    table.settle();
    let with = named_cells(&[("Name", "beta.txt"), ("Size", "12"), ("Kind", "Text")]);
    assert_eq!(shown(&table), [with]);
    sized.set(false);
    table.settle();
    assert_eq!(shown(&table), without);
}

/// The cursor stays on its column while others go and move, and once its own goes it is on the next of those that followed, else on the one before.
#[test]
fn the_cursor_keeps_its_column_while_others_are_hidden_and_moved() {
    let shown = signal(FILE_COLUMNS.to_vec());
    let mut mounted = Mounted::focused_on(arranged(shown, files), 300.0);
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("12"));
    let arrange = |mounted: &mut Mounted, columns: &[&'static str]| {
        shown.set(columns.to_vec());
        mounted.settle();
        mounted.pointed()
    };
    let same = arrange(&mut mounted, &["size", "kind"]);
    assert_eq!(same.as_deref(), Some("12"), "one before it is hidden");
    let same = arrange(&mut mounted, &["name", "kind", "size"]);
    assert_eq!(same.as_deref(), Some("12"), "it is moved to the end");
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Text"),
        "the arrows walk the columns as they stand now"
    );
    let next = arrange(&mut mounted, &["name", "size"]);
    assert_eq!(next.as_deref(), Some("12"), "the next column takes it");
    let before = arrange(&mut mounted, &["name"]);
    assert_eq!(before.as_deref(), Some("beta.txt"), "none follows it");
}

/// Columns that come, go and are named anew leave the rest of the table as it was: the rows scrolled to, the cursor, and what is typed in a control of another column with the keyboard in it.
#[test]
fn a_table_keeps_its_place_while_its_columns_change() {
    let shown = signal(FILE_COLUMNS.to_vec());
    let mut mounted = Mounted::focused_on(arranged(shown, || many(200)), 240.0);
    for _ in 0..3 {
        mounted.key(NamedKey::PageDown);
    }
    let rows = |mounted: &Mounted| -> Vec<(String, f32)> {
        let nodes = mounted.read();
        let first = |at: usize| nodes.iter().find(|node| node.parent == Some(at));
        nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.role == Role::Row)
            .map(|(at, row)| (first(at).expect("a cell").name.clone(), row.rect.y))
            .collect()
    };
    let (before, cursor) = (rows(&mounted), mounted.pointed());
    for columns in [vec!["name", "kind"], vec!["name", "kind", "size"]] {
        shown.set(columns);
        mounted.settle();
        assert_eq!(rows(&mounted), before);
        assert_eq!(mounted.pointed(), cursor);
    }
}

#[test]
fn a_control_in_a_cell_keeps_the_keyboard_while_other_columns_change() {
    let (shown, label) = (signal(true), signal("Size"));
    let rows: TableContent<Arc<str>, &'static str> = markup(move |table| {
        MarkupFlow::branch(
            table,
            move || ((shown.get(), label.get()), ()),
            move |table, _| match shown.peek() {
                true => Col::new("size", label.peek()).declare(table),
                false => Ok(()),
            },
        )?;
        Col::new("note", "Note").declare(table)?;
        let cells: RowContent<_, _> = markup(move |cells| {
            let field = Children::one(|| {
                crate::text_input(
                    crate::TextInputProps::props()
                        .value(signal(String::new()))
                        .label("Draft")
                        .build(),
                )
            });
            let size = CellProps::props().column("size").text("12");
            MarkupCall::call(cells, size.build(), cell)?;
            let note = CellProps::props().column("note").text("Note");
            MarkupCall::call(cells, note.children(field).build(), cell)
        });
        let row = TableRowProps::props().key(Arc::from("a")).children(cells);
        MarkupCall::call(table, row.build(), row_decl)
    });
    let mut table = Grid::mount(TableProps::props().children(rows).label("Files").build());
    table.focus(Role::TextInput);
    table.key(Key::Char('h'), plain());
    shown.set(false);
    table.settle();
    assert_eq!(table.names(Role::ColumnHeader), ["Note"]);
    table.key(Key::Char('i'), plain());
    shown.set(true);
    table.settle();
    label.set("Bytes");
    table.settle();
    assert_eq!(table.names(Role::ColumnHeader), ["Bytes", "Note"]);
    table.key(Key::Char('!'), plain());
    let field = table.find(Role::TextInput, "Draft");
    assert_eq!(field.value, Some(telar::Value::Text("hi!".into())));
    assert!(field.focused, "the keyboard stays in the field");
}

/// The first column to wrap makes its rows as tall as their lines and leaves the view on the rows it showed.
#[test]
fn a_column_that_starts_to_wrap_grows_its_rows_where_they_stand() {
    let wraps = signal(false);
    let rows: TableContent<Arc<str>, &'static str> = markup(move |table| {
        MarkupFlow::branch(
            table,
            move || (wraps.get(), ()),
            move |table, _| Col::new("name", "Name").wrap(wraps.peek()).declare(table),
        )?;
        MarkupEach::each(
            table,
            || wordy(60),
            |row: &Row| row.0.clone(),
            |rows, row| {
                let name = row.peek().1.swap_remove(0);
                let props = TableRowProps::props().children(cells_of(vec![name]));
                MarkupCall::call(rows, props.build(), row_decl)
            },
            0.0,
        )
    });
    let mut mounted = Mounted::focused_on(rows, 240.0);
    for _ in 0..2 {
        mounted.key(NamedKey::PageDown);
    }
    let cursor = mounted.pointed();
    let tallest = |mounted: &Mounted| {
        let rows = mounted.of_role(Role::Row).into_iter().skip(1);
        rows.map(|row| row.rect.height).fold(0.0, f32::max)
    };
    let flat = tallest(&mounted);
    wraps.set(true);
    mounted.settle();
    mounted.settle();
    assert!(tallest(&mounted) > flat, "the rows hold their lines");
    assert_eq!(mounted.pointed(), cursor);
    let header = mounted.header("Name").rect;
    let nodes = mounted.read();
    let seen = nodes
        .iter()
        .find(|node| Some(&node.name) == cursor.as_ref() && node.role == Role::GridCell)
        .expect("the cursor's cell is built");
    assert!(
        seen.rect.y + seen.rect.height > header.y + header.height && seen.rect.y < 240.0,
        "the cursor's row is still in view: {:?}",
        seen.rect
    );
}

/// Two rows that come to share a key are the application's to mend, and nobody using it is shown a table gone meanwhile.
#[test]
fn a_table_shows_what_it_showed_while_its_rows_share_a_key() {
    let rows = signal(files());
    let mut table = Grid::mount(over(rows, signal(Vec::new()), true));
    let shown = table.names(Role::GridCell);
    rows.update(|rows| rows[1].0 = "b".into());
    table.settle();
    assert_eq!(table.names(Role::GridCell), shown);
    rows.update(|rows| rows[1] = table_row("d", ["delta.md", "3", "Text"]));
    table.settle();
    assert_eq!(table.names(Role::GridCell)[3..6], ["delta.md", "3", "Text"]);
}

/// A row wide enough for its cells is washed and pressed under all of them, and so is the header, once the columns take more than the view and it scrolls sideways.
#[test]
fn a_row_and_the_header_are_as_wide_as_their_columns() {
    let columns = FILE_COLUMNS.map(|id| Col::new(id, id).fixed(300.0));
    let mounted = Mounted::mount(content(columns.to_vec(), files), 300.0, true);
    let nodes = mounted.read();
    let rows = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.role == Role::Row);
    for (at, row) in rows {
        let cells = nodes.iter().filter(|node| node.parent == Some(at));
        let end = cells
            .map(|cell| cell.rect.x + cell.rect.width)
            .fold(0.0, f32::max);
        assert!(end >= 900.0, "three columns of 300: {end}");
        assert!(
            row.rect.x + row.rect.width >= end,
            "the row ends at {} and its last cell at {end}",
            row.rect.x + row.rect.width
        );
    }
}

/// Cells keep standing under their headers as a column is resized, read either way.
#[test]
fn cells_line_up_with_their_headers_after_a_resize() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for width in [90.0, 137.0, 520.0] {
            let widths = signal(ColumnWidths::new());
            let mut table = {
                let props = TableProps::props()
                    .children(content(resizable_columns(), files))
                    .widths(widths)
                    .label("Files")
                    .build();
                Grid::mount_reading(direction, props)
            };
            widths.set(ColumnWidths::from([("size", width)]));
            table.settle();
            assert_eq!(table.width_of("Size"), width);
            let first = &under_headers(&table.read(), Role::Cell)[0];
            let expected = named_cells(&[("Name", "beta.txt"), ("Size", "12"), ("Kind", "Text")]);
            assert_eq!(*first, expected, "{direction:?} at {width}");
            let (name, size) = ("Name", "Size");
            let [name, size] = [name, size].map(|name| table.find(Role::ColumnHeader, name).rect);
            match direction {
                Direction::Ltr => assert_eq!(name.x + name.width, size.x),
                Direction::Rtl => assert_eq!(size.x + size.width, name.x),
            }
        }
    }
}

/// Shares say how flexible columns divide what the fixed ones leave, never how much of it they take.
#[test]
fn flexible_columns_fill_what_the_fixed_ones_leave_however_small_their_shares() {
    let columns = vec![
        Col::new("name", "Name").flex(0.2),
        Col::new("size", "Size").fixed(100.0),
        Col::new("kind", "Kind").flex(0.4),
    ];
    let mounted = Mounted::mount(content(columns, files), 300.0, true);
    let nodes = mounted.read();
    let widths = nodes
        .iter()
        .filter(|node| node.role == Role::ColumnHeader)
        .map(|node| node.rect.width);
    let widths = Vec::from_iter(widths);
    let room = 400.0 - ScrollbarStyle::default().width;
    assert_eq!(widths[1], 100.0);
    assert_eq!(widths.iter().sum::<f32>(), room);
    assert!(widths[2] > widths[0] * 1.5, "{widths:?}");
}

/// Runs `within` on a surface of whole cells, 8 by 16 px each, as a terminal is.
fn on_whole_cells<T>(within: impl FnOnce() -> T) -> T {
    let window = telar::surface_conventions();
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        grid: telar::LayoutGrid::new(8.0, 16.0).expect("a positive, finite step"),
        ..window
    });
    let held = within();
    telar::backend::set_surface_conventions(window);
    held
}

/// In a terminal every edge between two columns stands on a whole cell, the same one in the header and in every row, whether the columns fit or scroll sideways.
#[test]
fn columns_stand_on_whole_cells_of_a_terminal_in_the_header_and_in_every_row() {
    let edges = [101.0, 397.0].map(|fixed| {
        let columns = vec![
            Col::new("name", "Name"),
            Col::new("size", "Size").fixed(fixed),
            Col::new("kind", "Kind").flex(2.0),
        ];
        let nodes = on_whole_cells(|| Mounted::mount(content(columns, files), 304.0, true).read());
        let edges = |row: usize| {
            let cells = nodes.iter().filter(|node| node.parent == Some(row));
            Vec::from_iter(cells.map(|cell| (cell.rect.x, cell.rect.x + cell.rect.width)))
        };
        let rows = nodes.iter().enumerate();
        let rows = rows.filter(|(_, node)| node.role == Role::Row);
        Vec::from_iter(rows.map(|(at, _)| edges(at)))
    });
    for rows in edges {
        assert_eq!(rows.len(), 4, "a header and three rows");
        for row in &rows {
            assert_eq!(*row, rows[0], "a row's cells stand under their headers");
            let whole = |at: f32| at % 8.0 == 0.0;
            assert!(
                row.iter().all(|&(start, end)| whole(start) && whole(end)),
                "{row:?}"
            );
        }
    }
}

/// The row a reader hears for each of `rows`, in order, and the cells of it that name it.
fn headed(nodes: &[AccessNode]) -> Vec<(String, Vec<String>)> {
    let rows = nodes.iter().enumerate();
    let rows = rows.filter(|(at, node)| {
        let mut cells = nodes.iter().filter(|cell| cell.parent == Some(*at));
        node.role == Role::Row && cells.all(|cell| cell.role != Role::ColumnHeader)
    });
    rows.map(|(at, row)| {
        let heading = nodes
            .iter()
            .filter(|cell| cell.parent == Some(at) && cell.role == Role::RowHeader);
        (
            row.name.clone(),
            heading.map(|cell| cell.name.clone()).collect(),
        )
    })
    .collect()
}

/// A reader going down a column hears what each value belongs to, whether the table is read or walked, and the row it is on by the same words.
#[test]
fn the_cells_of_a_column_that_heads_rows_name_them() {
    let columns = || {
        vec![
            Col::new("name", "Name").heads_rows(),
            Col::new("size", "Size"),
            Col::new("kind", "Kind"),
        ]
    };
    let expected =
        ["beta.txt", "Alpha.rs", "gamma.png"].map(|name| (name.to_owned(), vec![name.to_owned()]));
    let props = TableProps::props().children(content(columns(), files));
    let read = Grid::mount(props.label("Files").build());
    assert_eq!(headed(&read.read()), expected, "read as a table");
    assert_eq!(read.names(Role::Cell)[..2], ["12", "Text"]);
    drop(read);
    let mut walked = Mounted::mount(content(columns(), files), 300.0, true);
    assert_eq!(headed(&walked.read()), expected, "walked as a grid");
    let named_alpha = walked.of_role(Role::RowHeader)[1].rect;
    walked.click(named_alpha);
    assert_eq!(walked.selected.peek().as_deref(), Some("a"));
}

#[test]
fn a_row_headed_by_several_columns_is_named_by_them_in_order_and_by_what_they_say_now() {
    let first = signal(String::from("Ada"));
    let people: TableContent<Arc<str>, &'static str> = markup(move |table| {
        for id in ["first", "last", "role"] {
            let column = Col::new(id, id);
            match id {
                "role" => column.declare(table)?,
                _ => column.heads_rows().declare(table)?,
            }
        }
        let cells: RowContent<_, &'static str> = markup(move |cells| {
            let named = CellProps::props().column("first");
            MarkupCall::call(cells, named.text(first).build(), cell)?;
            for (column, text) in [("last", "Lovelace"), ("role", "Engineer")] {
                let props = CellProps::props().column(column).text(text);
                MarkupCall::call(cells, props.build(), cell)?;
            }
            Ok(())
        });
        let row = TableRowProps::props().key(Arc::from("a")).children(cells);
        MarkupCall::call(table, row.build(), row_decl)
    });
    let mut table = Grid::mount(TableProps::props().children(people).label("People").build());
    let named = |table: &Grid| headed(&table.read())[0].0.clone();
    assert_eq!(named(&table), "Ada Lovelace");
    first.set(String::from("Augusta Ada"));
    table.settle();
    assert_eq!(named(&table), "Augusta Ada Lovelace");
}

#[test]
fn rows_are_named_while_a_column_that_heads_them_is_shown() {
    let mut all = columns();
    all[0] = all[0].clone().heads_rows();
    let shown = signal(vec!["size"]);
    let rows = arranged_from(all, shown, files);
    let mut table = Grid::mount(TableProps::props().children(rows).label("Files").build());
    let named = |table: &Grid| {
        let rows = headed(&table.read()).into_iter();
        Vec::from_iter(rows.map(|(name, _)| name))
    };
    assert_eq!(named(&table), ["", "", ""]);
    shown.set(vec!["size", "name"]);
    table.settle();
    assert_eq!(named(&table), ["beta.txt", "Alpha.rs", "gamma.png"]);
    shown.set(vec!["size"]);
    table.settle();
    assert_eq!(named(&table), ["", "", ""]);
}

/// Files that tie in every column but their name, in no order of their own.
fn tied() -> Vec<Row> {
    vec![
        table_row("b", ["beta.txt", "9", "Text"]),
        table_row("d", ["delta.txt", "12", "Text"]),
        table_row("a", ["Alpha.rs", "12", "Rust"]),
        table_row("c", ["gamma.rs", "9", "Rust"]),
    ]
}

fn tied_columns() -> Vec<Col> {
    vec![
        Col::new("name", "Name").sortable(true).heads_rows(),
        Col::new("size", "Size").sortable(true),
        Col::new("kind", "Kind").sortable(true),
    ]
}

/// Everything a table says of its sort to a reader: the way its headers say the rows are sorted, what they are described as, and what the status said last.
fn heard_of_the_sort(
    nodes: &[AccessNode],
) -> (Vec<(String, Option<SortDirection>, String)>, String) {
    let headers = nodes.iter().filter(|node| node.role == Role::ColumnHeader);
    let headers = headers.map(|node| {
        let description = node.description.as_deref().unwrap_or_default();
        (node.name.clone(), node.sort, description.to_owned())
    });
    let status = nodes.iter().find(|node| node.role == Role::Status);
    let status = status.map(|node| node.name.clone()).unwrap_or_default();
    (headers.collect(), status)
}

/// The rows by their names, in a table walked as a grid or read, whose headers are pressed on themselves in the first and on the button in them in the second.
#[test]
fn shift_sorts_by_one_more_column_and_a_third_press_leaves_it_out() {
    for walked in [true, false] {
        let props = TableProps::props()
            .children(content(tied_columns(), tied))
            .label("Files");
        let mut table = Grid::mount(match walked {
            true => props.on_activate(|_| ()).build(),
            false => props.build(),
        });
        let header = match walked {
            true => Role::ColumnHeader,
            false => Role::Button,
        };
        let rows = |table: &Grid| table.names(Role::RowHeader);
        let with_shift = |table: &mut Grid, name: &str| {
            table.holding(shift(), |table| table.click(header.clone(), name));
        };
        table.click(header.clone(), "Kind");
        assert_eq!(
            rows(&table),
            ["Alpha.rs", "gamma.rs", "beta.txt", "delta.txt"],
            "rows alike in it stay as they were listed"
        );
        with_shift(&mut table, "Size");
        assert_eq!(
            rows(&table),
            ["gamma.rs", "Alpha.rs", "beta.txt", "delta.txt"]
        );
        with_shift(&mut table, "Size");
        assert_eq!(
            rows(&table),
            ["Alpha.rs", "gamma.rs", "delta.txt", "beta.txt"],
            "the second column turned round, the first as it was"
        );
        let (headers, said) = heard_of_the_sort(&table.read());
        assert_eq!(
            headers,
            [
                ("Name".into(), None, String::new()),
                ("Size".into(), None, "Sorted descending, 2 of 2".into()),
                ("Kind".into(), Some(SortDirection::Ascending), String::new()),
            ],
            "only the first column says it as the header's sort"
        );
        assert_eq!(said, "Sorted by Kind, ascending, then Size, descending");
        with_shift(&mut table, "Size");
        assert_eq!(
            rows(&table),
            ["Alpha.rs", "gamma.rs", "beta.txt", "delta.txt"]
        );
        table.click(header.clone(), "Kind");
        table.click(header.clone(), "Kind");
        assert_eq!(
            rows(&table),
            ["beta.txt", "delta.txt", "Alpha.rs", "gamma.rs"],
            "as they were listed"
        );
        assert_eq!(heard_of_the_sort(&table.read()).1, "Not sorted");
    }
}

/// A press without Shift sorts by its column alone, whatever the rows were sorted by.
#[test]
fn a_press_sorts_by_its_column_alone() {
    let mut mounted = Mounted::mount(content(tied_columns(), tied), 300.0, true);
    mounted.sort.set(vec![
        TableSort {
            column: "kind",
            direction: SortDirection::Ascending,
        },
        TableSort {
            column: "size",
            direction: SortDirection::Ascending,
        },
    ]);
    mounted.settle();
    mounted.click(mounted.header("Size").rect);
    assert_eq!(*mounted.log.borrow(), ["sort size descending"]);
}

/// The keyboard sorts by several columns as the pointer does, from the header its cursor rests on.
#[test]
fn enter_and_space_on_a_header_sort_with_shift_after_the_others() {
    let mut table = Grid::mount(
        TableProps::props()
            .children(content(tied_columns(), tied))
            .on_activate(|_| ())
            .label("Files")
            .build(),
    );
    table.focus(Role::Grid);
    table.key(Key::Named(NamedKey::ArrowUp), plain());
    table.key(Key::Named(NamedKey::End), plain());
    table.key(Key::Named(NamedKey::Enter), plain());
    table.key(Key::Named(NamedKey::ArrowLeft), plain());
    table.key(Key::Named(NamedKey::Space), shift());
    assert_eq!(
        table.names(Role::RowHeader),
        ["gamma.rs", "Alpha.rs", "beta.txt", "delta.txt"]
    );
}

/// What a table was sorted by from outside is no news of the person's making, so nothing is announced.
#[test]
fn a_sort_the_application_writes_is_not_announced() {
    let mut mounted = Mounted::mount(content(tied_columns(), tied), 300.0, true);
    mounted.sort.set(vec![TableSort {
        column: "size",
        direction: SortDirection::Ascending,
    }]);
    mounted.settle();
    assert_eq!(heard_of_the_sort(&mounted.read()).1, "");
}

/// The rows a server sends are a part of more, and a reader hears where each stands among them all, or, where the server does not count them, only which it is.
#[test]
fn a_page_of_rows_says_where_each_stands_among_them_all() {
    for walked in [true, false] {
        for (known, expected) in [(Some(312), Some(313)), (None, None)] {
            let props = TableProps::props()
                .children(content(columns(), files))
                .rows_before(40usize)
                .label("Files");
            let props = match (walked, known) {
                (true, Some(total)) => props.rows_total(total).on_activate(|_| ()).build(),
                (true, None) => props.on_activate(|_| ()).build(),
                (false, Some(total)) => props.rows_total(total).build(),
                (false, None) => props.build(),
            };
            let table = Grid::mount(props);
            let rows = table
                .read()
                .into_iter()
                .filter(|node| node.role == Role::Row);
            let places = rows.map(|row| {
                let place = row.position.expect("a row says where it stands");
                (place.position.get(), place.size.map(NonZeroU32::get))
            });
            assert_eq!(
                Vec::from_iter(places),
                [1, 42, 43, 44].map(|at| (at, expected)),
                "the header counted before them"
            );
        }
    }
}

/// A table of rows counted from 1 to `count`, three to a page, the page shown in `page`.
fn paged(
    count: RwSignal<usize>,
    page: RwSignal<usize>,
    pages: RwSignal<usize>,
    chosen: RwSignal<Vec<Arc<str>>>,
) -> Grid {
    let rows = move || {
        let row = |at: usize| {
            table_row(
                at.to_string(),
                [format!("Row {at}"), "1".into(), "x".into()],
            )
        };
        (1..=count.get()).map(row).collect()
    };
    let props = TableProps::props()
        .children(content(tied_columns(), rows))
        .selection(chosen)
        .page_size(3usize)
        .page(page)
        .track_pages(pages)
        .label("Files");
    Grid::mount(props.build())
}

/// The rows a page shows, by name, and where each says it stands, the header first.
fn page_shown(table: &Grid) -> (Vec<String>, Vec<u32>) {
    let nodes = table.read();
    let rows = nodes.iter().filter(|node| node.role == Role::Row);
    let places = rows.map(|row| {
        let place = row.position.expect("a row says where it stands");
        assert_eq!(place.size.map(NonZeroU32::get), Some(8), "of them all");
        place.position.get()
    });
    (table.names(Role::RowHeader), places.collect())
}

#[test]
fn a_page_shows_its_rows_and_says_where_they_stand_among_them_all() {
    let (count, page, pages) = (signal(7), signal(1), signal(0));
    let mut table = paged(count, page, pages, signal(Vec::new()));
    assert_eq!(pages.get(), 3);
    let shown = |names: &[&str], places: &[u32]| {
        (
            names.iter().map(|name| (*name).to_owned()).collect(),
            places.to_vec(),
        )
    };
    assert_eq!(
        page_shown(&table),
        shown(&["Row 1", "Row 2", "Row 3"], &[1, 2, 3, 4])
    );
    page.set(3);
    table.settle();
    assert_eq!(page_shown(&table), shown(&["Row 7"], &[1, 8]));
    table.click(Role::ColumnHeader, "Name");
    table.click(Role::ColumnHeader, "Name");
    assert_eq!(
        page_shown(&table),
        shown(&["Row 1"], &[1, 8]),
        "the rows are sorted, then parted, and the page stays"
    );
}

/// Fewer rows than the page asked for needs show the last page there is, and the page asked for is there again as they come back.
#[test]
fn a_page_past_the_last_shows_the_last_and_is_not_forgotten() {
    let (count, page, pages) = (signal(7), signal(3), signal(0));
    let mut table = paged(count, page, pages, signal(Vec::new()));
    count.set(2);
    table.settle();
    assert_eq!(table.names(Role::RowHeader), ["Row 1", "Row 2"]);
    assert_eq!((page.get(), pages.get()), (3, 1));
    count.set(0);
    table.settle();
    assert_eq!(pages.get(), 1, "a page with nothing on it");
    count.set(7);
    table.settle();
    assert_eq!(table.names(Role::RowHeader), ["Row 7"]);
}

/// What is chosen stays chosen on a page not shown, and choosing all, or from one row to another, reaches every page.
#[test]
fn choosing_reaches_every_page() {
    let (page, chosen) = (signal(1), signal(Vec::new()));
    let mut table = paged(signal(7), page, signal(0), chosen);
    let keys = || {
        let mut keys = Vec::from_iter(chosen.get().iter().map(|key| key.to_string()));
        keys.sort();
        keys.concat()
    };
    table.click(Role::RowHeader, "Row 2");
    page.set(2);
    table.settle();
    assert_eq!(keys(), "2");
    table.holding(shift(), |table| table.click(Role::RowHeader, "Row 5"));
    assert_eq!(keys(), "2345");
    table.focus(Role::Grid);
    table.key(Key::Char('a'), ctrl());
    assert_eq!(keys(), "1234567");
}

/// A page turned to is read from its first row, where the cursor waits in the column it was in.
#[test]
fn turning_the_page_rests_the_cursor_on_its_first_row() {
    let page = signal(1);
    let mut table = paged(signal(7), page, signal(0), signal(Vec::new()));
    table.focus(Role::Grid);
    table.key(Key::Named(NamedKey::ArrowDown), plain());
    table.key(Key::Named(NamedKey::ArrowRight), plain());
    page.set(2);
    table.settle();
    table.key(Key::Named(NamedKey::ArrowLeft), plain());
    let pointed = |table: &Grid| {
        let nodes = table.read();
        let grid = nodes.iter().find(|node| node.role == Role::Grid);
        let at = grid.and_then(|grid| grid.active_descendant);
        let cell = nodes.iter().find(|node| node.id.is_some() && node.id == at);
        cell.map(|cell| cell.name.clone())
    };
    assert_eq!(pointed(&table).as_deref(), Some("Row 4"));
}

/// A row gone to by its key is shown wherever it is, its page turned to first.
#[test]
fn going_to_a_row_turns_to_its_page() {
    let (page, handle) = (signal(1), RowsHandle::new());
    let rows =
        || Vec::from_iter((1..=60).map(|at| table_row(at.to_string(), [format!("Row {at}")])));
    let mut table = Grid::mount(
        TableProps::props()
            .children(content(tied_columns()[..1].to_vec(), rows))
            .on_activate(|_| ())
            .page_size(20usize)
            .page(page)
            .handle(handle)
            .label("Files")
            .build(),
    );
    handle.go_to(&Arc::from("57"), telar::RowAlign::End, 0.0);
    table.settle();
    assert_eq!(page.get(), 3);
    let view = table.find(Role::Grid, "Files").rect;
    let row = table.find(Role::RowHeader, "Row 57").rect;
    assert!(
        row.y >= view.y && row.y + row.height <= view.y + view.height + 0.5,
        "{row:?} in {view:?}"
    );
}

#[test]
fn a_page_with_no_size_is_refused() {
    let refused = telar::testing::scoped(|| {
        let props = TableProps::props()
            .children(content(columns(), files))
            .page(signal(1));
        table(props.label("Files").build()).err()
    });
    let said = refused
        .as_ref()
        .expect("a page of how many rows?")
        .to_string();
    assert!(said.contains("page_size"), "{said}");
}

/// What the controls of a table's cells did, in order.
type Pressed = Rc<RefCell<Vec<&'static str>>>;

/// A row whose "size" cell holds `held`, between one named "beta.txt" and one saying "Text", in a table walked as a grid that tells `pressed` of a row activated, or read.
fn holding(
    walked: bool,
    pressed: &Pressed,
    held: impl Fn() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + Clone + 'static,
) -> Grid {
    let rows = markup(move |table| {
        for column in columns() {
            column.declare(table)?;
        }
        let held = held.clone();
        let cells: RowContent<_, &'static str> = markup(move |cells| {
            let held = held.clone();
            for (column, text) in [("name", "beta.txt"), ("size", "Acts"), ("kind", "Text")] {
                let props = CellProps::props().column(column).text(text);
                match column {
                    "size" => {
                        let held = Children::new(held.clone());
                        MarkupCall::call(cells, props.children(held).build(), cell)?
                    }
                    _ => MarkupCall::call(cells, props.build(), cell)?,
                };
            }
            Ok(())
        });
        let row = TableRowProps::props().key(Arc::from("a")).children(cells);
        MarkupCall::call(table, row.build(), row_decl)
    });
    let props = TableProps::props().children(rows).label("Files");
    let activated = Rc::clone(pressed);
    Grid::mount(match walked {
        true => props
            .on_activate(move |_| activated.borrow_mut().push("row"))
            .build(),
        false => props.build(),
    })
}

fn button_named(name: &'static str, pressed: &Pressed) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let pressed = Rc::clone(pressed);
    crate::button(
        crate::ButtonProps::props()
            .label(name)
            .on_press(move |_| pressed.borrow_mut().push(name))
            .build(),
    )
}

/// The node the grid's cursor points a reader at.
fn pointed_in(table: &Grid) -> Option<(Role, String)> {
    let nodes = table.read();
    let grid = nodes.iter().find(|node| node.role == Role::Grid)?;
    let at = grid.active_descendant?;
    let node = nodes.iter().find(|node| node.id == Some(at))?;
    Some((node.role.clone(), node.name.clone()))
}

/// A cell's one button is pressed from the grid, which stays the one Tab stop: the cursor rests on the button itself, and neither the keys nor the pointer choose the row by it.
#[test]
fn a_button_in_a_cell_is_pressed_from_the_grid() {
    let pressed = Pressed::default();
    let mut table = holding(true, &pressed, {
        let pressed = Rc::clone(&pressed);
        move || Ok(vec![button_named("Archive", &pressed)?])
    });
    table.focus(Role::Grid);
    table.key(Key::Named(NamedKey::ArrowRight), plain());
    assert_eq!(
        pointed_in(&table),
        Some((Role::Button, "Archive".to_owned()))
    );
    table.key(Key::Named(NamedKey::Enter), plain());
    table.key(Key::Named(NamedKey::Space), plain());
    table.click(Role::Button, "Archive");
    assert_eq!(*pressed.borrow(), ["Archive"; 3]);
    assert!(!table.chosen_rows().contains(&true));
    assert_eq!(table.focused().map(|node| node.role), Some(Role::Grid));
    table.key(Key::Named(NamedKey::ArrowRight), plain());
    table.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(pressed.borrow().last(), Some(&"row"), "beside it, the row");
}

#[test]
fn a_switch_in_a_cell_is_turned_from_the_grid() {
    let on = signal(false);
    let mut table = holding(true, &Pressed::default(), move || {
        let props = crate::SwitchProps::props().label("Shared").selected(on);
        Ok(vec![crate::switch(props.build())?])
    });
    table.focus(Role::Grid);
    table.key(Key::Named(NamedKey::ArrowRight), plain());
    table.key(Key::Named(NamedKey::Space), plain());
    assert!(on.get());
}

/// What is typed into keeps the keyboard, so its cell is entered with Enter or F2 and left with Escape, the cursor where it was.
#[test]
fn a_field_in_a_cell_is_entered_and_left() {
    let text = signal(String::new());
    let mut table = holding(true, &Pressed::default(), move || {
        let props = crate::TextInputProps::props().value(text).label("Note");
        Ok(vec![crate::text_input(props.build())?])
    });
    table.focus(Role::Grid);
    table.key(Key::Named(NamedKey::ArrowRight), plain());
    let grid = |table: &Grid| table.focused().map(|node| node.role) == Some(Role::Grid);
    assert!(grid(&table), "the cursor passing over it leaves it alone");
    for enter in [NamedKey::Enter, NamedKey::F2] {
        table.key(Key::Named(enter), plain());
        assert_eq!(
            table.focused().map(|node| node.name).as_deref(),
            Some("Note")
        );
        table.key(Key::Char('x'), plain());
        table.key(Key::Named(NamedKey::Escape), plain());
        assert!(grid(&table));
        assert_eq!(
            pointed_in(&table),
            Some((Role::TextInput, "Note".to_owned()))
        );
    }
    assert_eq!(text.get(), "xx");
}

/// Two buttons in one cell have no one press of the cell to answer, so they are worked inside it, Tab from one to the other.
#[test]
fn several_controls_in_a_cell_are_worked_inside_it() {
    let pressed = Pressed::default();
    let mut table = holding(true, &pressed, {
        let pressed = Rc::clone(&pressed);
        move || {
            Ok(vec![
                button_named("Edit", &pressed)?,
                button_named("Remove", &pressed)?,
            ])
        }
    });
    table.focus(Role::Grid);
    table.key(Key::Named(NamedKey::ArrowRight), plain());
    table.key(Key::Named(NamedKey::Enter), plain());
    let focused = |table: &Grid| table.focused().map(|node| node.name).unwrap_or_default();
    assert_eq!(focused(&table), "Edit");
    telar::focus::focus_next();
    table.settle();
    assert_eq!(focused(&table), "Remove");
    table.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(*pressed.borrow(), ["Remove"]);
    table.key(Key::Named(NamedKey::Escape), plain());
    assert_eq!(table.focused().map(|node| node.role), Some(Role::Grid));
}

/// A table read rather than walked has no cursor to press a control with, so each is a Tab stop, as it is anywhere on a page.
#[test]
fn the_controls_of_a_table_read_are_tab_stops() {
    let pressed = Pressed::default();
    let mut table = holding(false, &pressed, {
        let pressed = Rc::clone(&pressed);
        move || Ok(vec![button_named("Archive", &pressed)?])
    });
    let mut stops = Vec::new();
    for _ in telar::focus::tab_order() {
        telar::focus::focus_next();
        table.settle();
        stops.extend(table.focused().map(|node| node.name));
        if stops.last().is_some_and(|name| name == "Archive") {
            break;
        }
    }
    assert_eq!(stops, ["Name", "Size", "Archive"]);
    table.key(Key::Named(NamedKey::Enter), plain());
    assert_eq!(*pressed.borrow(), ["Archive"]);
}

/// The height a theme gives a row is the row's own, not what its words stand in once the room above and below them is added.
#[test]
fn a_row_stands_at_the_height_of_the_tokens_whether_its_cells_wrap_or_not() {
    telar::set_theme(crate::test_support::TokensTheme {
        role: 7.0,
        tokens: Some(TableTokens {
            row_height: Some(56.0),
            ..Default::default()
        }),
    });
    for wrap in [false, true] {
        let mut columns = columns();
        columns[0] = columns[0].clone().wrap(wrap);
        let mounted = Mounted::mount(content(columns, files), 300.0, true);
        let heights = mounted.of_role(Role::Row).into_iter();
        let heights = Vec::from_iter(heights.map(|row| row.rect.height));
        assert_eq!(heights, [56.0; 4], "wrap {wrap}");
    }
}

/// A table, and whatever is around it, mounted in a window of its own, where what it opens over itself is drawn and heard too.
struct Stage {
    tree: Scoped<ComponentList>,
}

impl Stage {
    fn new(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let stage = Self {
            tree: telar::testing::mount(build, 640, 480),
        };
        stage.settle();
        stage
    }

    fn settle(&self) {
        telar::testing::settle_motion();
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn key(&mut self, key: NamedKey) {
        self.send(named(key));
    }

    /// `key` pressed with `modifiers` held down around it, and let go of after.
    fn chord(&mut self, key: Key, modifiers: telar::ModifiersState) {
        self.send(Event::ModifiersChanged { modifiers });
        self.send(telar::testing::key_with(key, modifiers));
        self.send(Event::ModifiersChanged {
            modifiers: telar::ModifiersState::default(),
        });
    }

    fn shift(&mut self, key: NamedKey) {
        self.chord(Key::Named(key), shift());
    }

    fn read(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn names(&self, role: Role) -> Vec<String> {
        let nodes = self.read().into_iter().filter(|node| node.role == role);
        nodes.map(|node| node.name).collect()
    }

    fn node(&self, role: Role, name: &str) -> AccessNode {
        self.read()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("a {role:?} called `{name}`"))
    }

    /// What holds the keyboard as a reader is told it: the control itself, or the one it says its cursor rests on.
    fn at(&self) -> Option<(Role, String)> {
        let nodes = self.read();
        let focused = nodes.iter().find(|node| node.focused)?;
        let at = match focused.active_descendant {
            Some(at) => nodes.iter().find(|node| node.id == Some(at))?,
            None => focused,
        };
        Some((at.role.clone(), at.name.clone()))
    }

    fn focus(&mut self, role: Role) {
        let control = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == role)
            .unwrap_or_else(|| panic!("a {role:?}"));
        telar::focus::request(control.id);
        self.settle();
    }

    fn click(&mut self, role: Role, name: &str) {
        let (x, y) = center(self.node(role, name).rect);
        self.send(press(x, y));
        self.send(release(x, y));
    }

    fn secondary_click(&mut self, role: Role, name: &str) {
        let (x, y) = center(self.node(role, name).rect);
        for event in telar::testing::secondary_click(x, y) {
            self.send(event);
        }
    }

    /// A finger held on it until it is a long press, and lifted.
    fn long_press(&mut self, role: Role, name: &str) {
        let (x, y) = center(self.node(role, name).rect);
        self.hold_finger(x, y);
        self.send(telar::testing::finger_release(x, y));
    }

    fn hold_finger(&mut self, x: f64, y: f64) {
        self.send(telar::testing::finger_press(x, y));
        telar::testing::advance_time(telar::use_theme_tokens().motion_long_press());
        self.settle();
    }
}

#[path = "table.header_menu.test.rs"]
mod header_menu;

#[path = "table.open_rows.test.rs"]
mod open_rows;

#[path = "table.cells.test.rs"]
mod cells;

#[path = "table.column_order.test.rs"]
mod column_order;

#[path = "table.column_pins.test.rs"]
mod column_pins;

#[path = "table.details.test.rs"]
mod details;

#[path = "table.narrow.test.rs"]
mod narrow;

#[path = "table.groups.test.rs"]
mod groups;

#[path = "table.totals.test.rs"]
mod totals;
