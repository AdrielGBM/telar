use super::*;
use crate::collections::table::cell_ranges::{CellRange, CellRanges, CellSpan};
use crate::{ContextMenuProps, context_menu};
use telar::ModifiersState;
use telar::testing::{finger_moved, finger_press, finger_release, moved};

type Ranges = CellRanges<Arc<str>, &'static str>;

fn ctrl_shift() -> ModifiersState {
    ModifiersState {
        is_shift: true,
        ..ctrl()
    }
}

/// `count` rows whose cells say their column and the row they are in, as "b3".
fn rows_of(count: usize) -> Vec<Row> {
    (0..count)
        .map(|row| {
            table_row(
                row.to_string(),
                ["a", "b", "c"].map(|of| format!("{of}{row}")),
            )
        })
        .collect()
}

/// The cell of `row` in `column`.
fn cell_at(row: &str, column: &'static str) -> CellRange<Arc<str>, &'static str> {
    CellRange::cell(&Arc::from(row), &column)
}

/// The cells from the first of two to the other.
fn between(from: (&str, &'static str), to: (&str, &'static str)) -> Ranges {
    CellRange::new(
        CellSpan::Between(Arc::from(from.0), Arc::from(to.0)),
        CellSpan::Between(from.1, to.1),
    )
    .into()
}

/// A grid whose cells are chosen, in a window and in a [`context_menu`] of the application's holding a row called "Copy link", and what it told of them.
struct Sheet {
    stage: Stage,
    rows: RwSignal<Vec<Row>>,
    ranges: RwSignal<Ranges>,
    sort: RwSignal<Vec<TableSort<&'static str>>>,
    heard: Rc<RefCell<Vec<Ranges>>>,
}

impl Sheet {
    fn of(count: usize) -> Self {
        Self::reading(Direction::Ltr, count)
    }

    fn reading(direction: Direction, count: usize) -> Self {
        let (rows, ranges) = (signal(rows_of(count)), signal(Ranges::default()));
        let (sort, heard) = (signal(Vec::new()), Rc::<RefCell<Vec<Ranges>>>::default());
        let hears = Rc::clone(&heard);
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            crate::test_support::keyboard(telar::KeyboardConvention::Pc);
            let target = Children::one(move || {
                let hears = Rc::clone(&hears);
                let columns = vec![
                    Col::new("name", "A").sortable(true),
                    Col::new("size", "B"),
                    Col::new("kind", "C"),
                ];
                let props = TableProps::props()
                    .children(content(columns, move || rows.get()))
                    .sort(sort)
                    .cell_selection(ranges)
                    .on_cell_selection_change(move |ranges| hears.borrow_mut().push(ranges))
                    .label("Sheet");
                table(props.build())
            });
            context_menu(
                ContextMenuProps::props()
                    .target(target)
                    .children(crate::test_support::menu_items(&["Copy link"]))
                    .build(),
            )
            .expect("the menu builds")
        });
        Self {
            stage,
            rows,
            ranges,
            sort,
            heard,
        }
    }

    /// The cells a reader is told are chosen, in the order they are read.
    fn chosen(&self) -> Vec<String> {
        let cells = self.stage.read().into_iter();
        cells
            .filter(|node| node.role == Role::GridCell && node.toggled == Some(telar::Toggled::On))
            .map(|node| node.name)
            .collect()
    }

    fn cursor(&self) -> String {
        self.stage.at().expect("the grid holds the keyboard").1
    }

    /// The status of the grid, which tells a reader how large what is chosen is.
    fn said(&self) -> String {
        let nodes = self.stage.read().into_iter();
        let said = nodes.filter(|node| node.role == Role::Status);
        said.map(|node| node.name).collect()
    }

    fn middle_of(&self, cell: &str) -> (f64, f64) {
        center(self.stage.node(Role::GridCell, cell).rect)
    }

    fn click(&mut self, cell: &str) {
        self.stage.click(Role::GridCell, cell);
    }

    fn click_with(&mut self, cell: &str, modifiers: ModifiersState) {
        self.stage.send(Event::ModifiersChanged { modifiers });
        self.click(cell);
        self.stage.send(Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
    }

    /// The mouse pressed on `from`, taken to each of `over` and let go of on the last.
    fn drag(&mut self, from: &str, over: &[&str]) {
        let (x, y) = self.middle_of(from);
        self.stage.send(press(x, y));
        let mut at = (x, y);
        for cell in over {
            at = self.middle_of(cell);
            self.stage.send(moved(at.0, at.1));
        }
        self.stage.send(release(at.0, at.1));
    }

    fn drag_with(&mut self, from: &str, over: &[&str], modifiers: ModifiersState) {
        self.stage.send(Event::ModifiersChanged { modifiers });
        self.drag(from, over);
        self.stage.send(Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
    }

    fn wait(&self, millis: u64) {
        telar::testing::advance_time(std::time::Duration::from_millis(millis));
        self.stage.settle();
    }
}

/// A press chooses the cell under it alone, with Shift every cell from there to the one pressed, and with Ctrl adds a cell to the others or takes one of them away; a reader is told of each cell whether it is chosen and that several can be, and of no row that it is.
#[test]
fn a_press_chooses_a_cell_shift_a_range_and_ctrl_adds_and_takes_away() {
    let mut sheet = Sheet::of(4);
    let grid = sheet.stage.node(Role::Grid, "Sheet");
    assert!(grid.multiselectable);
    let mut rows = sheet.stage.read().into_iter();
    assert!(rows.all(|node| node.role != Role::Row || node.toggled.is_none()));
    assert_eq!(sheet.chosen(), Vec::<String>::new());

    sheet.click("b1");
    assert_eq!(sheet.chosen(), ["b1"]);
    assert_eq!(sheet.ranges.peek(), cell_at("1", "size").into());
    assert_eq!(sheet.cursor(), "b1");
    sheet.click_with("c2", shift());
    assert_eq!(sheet.chosen(), ["b1", "c1", "b2", "c2"]);
    assert_eq!(sheet.said(), "2 rows by 2 columns");
    sheet.click_with("a0", shift());
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1"]);
    sheet.click_with("c3", ctrl());
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1", "c3"]);
    sheet.click_with("b0", ctrl());
    assert_eq!(sheet.chosen(), ["a0", "a1", "b1", "c3"]);
    sheet.click_with("b0", ctrl());
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1", "c3"]);
    sheet.click("a3");
    assert_eq!(sheet.chosen(), ["a3"]);
    assert_eq!(sheet.heard.borrow().last(), Some(&sheet.ranges.peek()));
}

/// The mouse dragged from a cell chooses every one to the cell it is on, growing and shrinking as it goes; with Ctrl what it covers is added, or taken away where it started on a cell chosen, and letting go of it does neither again.
#[test]
fn dragging_chooses_from_the_cell_pressed_to_the_pointer() {
    let mut sheet = Sheet::of(4);
    sheet.drag("a0", &["b1", "c2", "b1"]);
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1"]);
    assert_eq!(sheet.cursor(), "b1");
    assert_eq!(sheet.said(), "2 rows by 2 columns");
    sheet.drag_with("c3", &["b3", "c3"], ctrl());
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1", "c3"]);
    sheet.drag_with("a0", &["a1"], ctrl());
    assert_eq!(sheet.chosen(), ["b0", "b1", "c3"]);
}

/// Escape pressed while the mouse drags a range puts back what was chosen before it.
#[test]
fn escape_puts_back_what_a_drag_changed() {
    let mut sheet = Sheet::of(4);
    sheet.click("c3");
    let (x, y) = sheet.middle_of("a0");
    sheet.stage.send(press(x, y));
    let (x, y) = sheet.middle_of("b1");
    sheet.stage.send(moved(x, y));
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1"]);
    sheet.stage.key(NamedKey::Escape);
    assert_eq!(sheet.chosen(), ["c3"]);
    sheet.stage.send(release(x, y));
}

/// A drag held past the end of the view scrolls on and takes in the rows that come, built or not when it began.
#[test]
fn a_drag_past_the_edge_scrolls_on_to_rows_not_yet_built() {
    let mut sheet = Sheet::of(200);
    let (x, y) = sheet.middle_of("a1");
    sheet.stage.send(press(x, y));
    let view = sheet.stage.node(Role::Grid, "Sheet").rect;
    let below = f64::from(view.y + view.height) + 30.0;
    let (x, _) = sheet.middle_of("b1");
    sheet.stage.send(moved(x, below));
    for _ in 0..80 {
        sheet.wait(50);
    }
    sheet.stage.send(release(x, below));
    let chosen = sheet.ranges.peek();
    let [range] = chosen.ranges() else {
        panic!("one range: {chosen:?}");
    };
    let CellSpan::Between(from, to) = &range.rows else {
        panic!("from one row to another: {range:?}");
    };
    assert_eq!(&**from, "1");
    assert!(to.parse::<usize>().unwrap() > 40, "it got to row {to}");
    assert_eq!(range.columns, CellSpan::Between("name", "size"));
    assert_eq!(sheet.cursor(), format!("b{to}"));
}

/// A finger that moves at once scrolls and chooses nothing; held on a cell first, it starts a range there that it stretches as it moves, the rows staying still under it.
#[test]
fn a_finger_held_on_a_cell_chooses_a_range_and_one_that_moves_scrolls() {
    let mut sheet = Sheet::of(200);
    let (x, y) = sheet.middle_of("a3");
    let first = |sheet: &Sheet| sheet.stage.node(Role::GridCell, "a3").rect.y;
    let stood = first(&sheet);
    let drag = |sheet: &mut Sheet, to: (f64, f64), by: f32| {
        sheet.stage.send(Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: by },
            x: to.0,
            y: to.1,
            delivery: Delivery::Direct,
        });
        sheet.stage.send(finger_moved(to.0, to.1));
    };
    sheet.stage.send(finger_press(x, y));
    drag(&mut sheet, (x, y - 30.0), -30.0);
    sheet.wait(1000);
    sheet.stage.send(finger_release(x, y - 30.0));
    assert_eq!(sheet.chosen(), Vec::<String>::new());
    assert_eq!(first(&sheet), stood - 30.0);

    let (x, y) = sheet.middle_of("a3");
    let stood = first(&sheet);
    sheet.stage.hold_finger(x, y);
    assert_eq!(sheet.chosen(), ["a3"]);
    let (to, down) = sheet.middle_of("b4");
    drag(&mut sheet, (to, down), (down - y) as f32);
    assert_eq!(first(&sheet), stood);
    assert_eq!(sheet.chosen(), ["a3", "b3", "a4", "b4"]);
    sheet.stage.send(finger_release(to, down));
    assert_eq!(sheet.chosen(), ["a3", "b3", "a4", "b4"]);
    assert_eq!(sheet.said(), "2 rows by 2 columns");
    assert_eq!(sheet.stage.names(Role::MenuItem), Vec::<String>::new());
}

/// A finger held on a cell and lifted where it was asks for the menu around the table, the cell chosen.
#[test]
fn a_finger_held_and_lifted_asks_for_the_menu_around_the_table() {
    let mut sheet = Sheet::of(4);
    sheet.stage.long_press(Role::GridCell, "b2");
    assert_eq!(sheet.chosen(), ["b2"]);
    assert_eq!(sheet.stage.names(Role::MenuItem), ["Copy link"]);
}

/// The arrows choose the cell they reach; with Shift they stretch the range from where it started, with Ctrl too to the edges of the table, never onto the header.
#[test]
fn the_arrows_choose_a_cell_and_with_shift_a_range() {
    let mut sheet = Sheet::of(4);
    sheet.click("a0");
    sheet.stage.key(NamedKey::ArrowDown);
    sheet.stage.key(NamedKey::ArrowRight);
    assert_eq!(sheet.chosen(), ["b1"]);
    sheet.stage.shift(NamedKey::ArrowRight);
    sheet.stage.shift(NamedKey::ArrowDown);
    assert_eq!(sheet.chosen(), ["b1", "c1", "b2", "c2"]);
    assert_eq!(sheet.cursor(), "c2");
    sheet.stage.shift(NamedKey::ArrowLeft);
    sheet.stage.shift(NamedKey::ArrowLeft);
    assert_eq!(sheet.chosen(), ["a1", "b1", "a2", "b2"]);
    let edge = |sheet: &mut Sheet, key| sheet.stage.chord(Key::Named(key), ctrl_shift());
    edge(&mut sheet, NamedKey::ArrowUp);
    assert_eq!(sheet.chosen(), ["a0", "b0", "a1", "b1"]);
    sheet.stage.shift(NamedKey::ArrowUp);
    assert_eq!(sheet.cursor(), "a0", "the header is no cell to choose");
    edge(&mut sheet, NamedKey::End);
    assert_eq!(sheet.chosen(), ["b1", "c1", "b2", "c2", "b3", "c3"]);
    sheet.stage.shift(NamedKey::Home);
    assert_eq!(sheet.chosen(), ["a1", "b1", "a2", "b2", "a3", "b3"]);
    sheet.stage.key(NamedKey::ArrowUp);
    assert_eq!(sheet.chosen(), ["a2"]);
}

/// Ctrl+A chooses every cell, Ctrl+Space the column of the cursor and Shift+Space its row, which Shift with an arrow then stretches by whole columns and rows, and Escape leaves the cell of the cursor alone.
#[test]
fn whole_rows_columns_and_the_table_are_chosen_from_the_keyboard() {
    let mut sheet = Sheet::of(3);
    sheet.click("b1");
    sheet.stage.chord(Key::Char('a'), ctrl());
    assert_eq!(sheet.chosen().len(), 9);
    sheet.stage.key(NamedKey::Escape);
    assert_eq!(sheet.chosen(), ["b1"]);
    sheet.stage.chord(Key::Named(NamedKey::Space), ctrl());
    assert_eq!(sheet.chosen(), ["b0", "b1", "b2"]);
    sheet
        .rows
        .update(|rows| rows.push(table_row("9", ["a9", "b9", "c9"])));
    sheet.stage.settle();
    assert_eq!(
        sheet.chosen(),
        ["b0", "b1", "b2", "b9"],
        "a row that comes is in it"
    );
    sheet.stage.shift(NamedKey::ArrowRight);
    assert_eq!(sheet.chosen().len(), 8);
    sheet.click("b1");
    sheet.stage.shift(NamedKey::Space);
    assert_eq!(sheet.chosen(), ["a1", "b1", "c1"]);
    sheet.stage.shift(NamedKey::ArrowDown);
    assert_eq!(sheet.chosen(), ["a1", "b1", "c1", "a2", "b2", "c2"]);
}

/// Read right to left the first column is on the right, and the arrows along a row follow the way it is read.
#[test]
fn ranges_follow_the_way_the_table_is_read() {
    let mut sheet = Sheet::reading(Direction::Rtl, 3);
    let [a, b] = ["a0", "b0"].map(|cell| sheet.middle_of(cell).0);
    assert!(a > b);
    sheet.click("a0");
    sheet.stage.shift(NamedKey::ArrowLeft);
    assert_eq!(sheet.chosen(), ["a0", "b0"]);
    sheet.stage.shift(NamedKey::ArrowRight);
    assert_eq!(sheet.chosen(), ["a0"]);
    sheet.drag("c0", &["b1"]);
    assert_eq!(sheet.chosen(), ["b0", "c0", "b1", "c1"]);
}

/// A range stays on the rows at its corners as they are sorted, holding those that stand between them now, and holds nothing while one of them is gone.
#[test]
fn a_range_stays_on_its_corners_as_the_rows_move() {
    let sheet = Sheet::of(4);
    sheet.ranges.set(between(("1", "name"), ("2", "size")));
    sheet.stage.settle();
    assert_eq!(sheet.chosen(), ["a1", "b1", "a2", "b2"]);
    sheet.sort.set(vec![TableSort {
        column: "name",
        direction: SortDirection::Descending,
    }]);
    sheet.stage.settle();
    assert_eq!(sheet.chosen(), ["a2", "b2", "a1", "b1"]);
    sheet.rows.update(|rows| {
        rows.remove(2);
    });
    sheet.stage.settle();
    assert_eq!(sheet.chosen(), Vec::<String>::new());
    sheet.rows.set(rows_of(4));
    sheet.stage.settle();
    assert_eq!(sheet.chosen(), ["a2", "b2", "a1", "b1"]);
    assert!(
        sheet.heard.borrow().is_empty(),
        "the person changed nothing"
    );
}

/// The menu of any header chooses its column, one that sorts nothing included, and gives the keyboard back to the header.
#[test]
fn the_menu_of_a_header_chooses_its_column() {
    let mut sheet = Sheet::of(3);
    sheet.stage.long_press(Role::ColumnHeader, "B");
    assert_eq!(sheet.stage.names(Role::MenuItem), ["Select column"]);
    sheet.stage.click(Role::MenuItem, "Select column");
    assert_eq!(sheet.chosen(), ["b0", "b1", "b2"]);
    assert_eq!(sheet.said(), "3 rows by 1 column");
    assert_eq!(sheet.stage.at(), Some((Role::ColumnHeader, "B".into())));
    sheet.stage.key(NamedKey::ContextMenu);
    sheet.stage.key(NamedKey::Escape);
    sheet.stage.secondary_click(Role::ColumnHeader, "A");
    assert_eq!(
        sheet.stage.names(Role::MenuItemRadio),
        ["Sort ascending", "Sort descending"]
    );
    assert_eq!(sheet.stage.names(Role::MenuItem), ["Select column"]);
}

/// How large a range is is said once the keys that stretch it rest, and not at each step.
#[test]
fn the_size_of_a_range_is_said_once_it_settles() {
    let mut sheet = Sheet::of(4);
    sheet.click("a0");
    sheet.stage.shift(NamedKey::ArrowDown);
    sheet.wait(200);
    sheet.stage.shift(NamedKey::ArrowDown);
    sheet.wait(400);
    assert_eq!(sheet.said(), "");
    sheet.wait(200);
    assert_eq!(sheet.said(), "3 rows by 1 column");
}

#[path = "table.copy.test.rs"]
mod copying;
