use super::*;
use crate::{CellRange, CellRanges, CellSpan};
use telar::testing::moved;

type Pins = ColumnPins<&'static str>;

/// The lane the scroll's bar is drawn in, which a row's cells stop short of on the right.
fn lane() -> f32 {
    ScrollbarStyle::default().width
}

fn pins(start: &[&'static str], end: &[&'static str]) -> Pins {
    ColumnPins {
        start: start.to_vec(),
        end: end.to_vec(),
    }
}

/// Columns that take 1120 px, more than the 640 of the window.
fn wide_columns() -> Vec<Col> {
    vec![
        Col::new("name", "Name").fixed(120.0).movable().pinnable(),
        Col::new("size", "Size").fixed(900.0).movable().pinnable(),
        Col::new("kind", "Kind")
            .fixed(100.0)
            .resizable(true)
            .movable()
            .pinnable(),
    ]
}

/// The files of a project in a window narrower than their columns, some pinned, and the pins it told of.
struct Pinned {
    stage: Stage,
    pinned: RwSignal<Pins>,
    chosen: RwSignal<CellRanges<Arc<str>, &'static str>>,
    heard: Rc<RefCell<Vec<Pins>>>,
}

/// How a test's table is walked: read, walked by its rows, or by its cells, each chosen apart.
#[derive(Clone, Copy, PartialEq)]
enum Walked {
    Read,
    Rows,
    Cells,
}

impl Pinned {
    fn of(walked: Walked, direction: Direction, pinned: Pins) -> Self {
        Self::holding(files, walked, direction, wide_columns(), pinned)
    }

    fn holding(
        rows: fn() -> Vec<Row>,
        walked: Walked,
        direction: Direction,
        columns: Vec<Col>,
        pinned: Pins,
    ) -> Self {
        let (pinned, chosen) = (signal(pinned), signal(CellRanges::default()));
        let heard = Rc::<RefCell<Vec<Pins>>>::default();
        let hears = Rc::clone(&heard);
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            let props = TableProps::props()
                .children(content(columns, rows))
                .pinned(pinned)
                .on_pinned_change(move |pins| hears.borrow_mut().push(pins))
                .label("Files");
            match walked {
                Walked::Read => table(props.build()),
                Walked::Rows => table(props.on_activate(|_| {}).build()),
                Walked::Cells => table(props.cell_selection(chosen).build()),
            }
            .expect("the table builds")
        });
        Self {
            stage,
            pinned,
            chosen,
            heard,
        }
    }

    /// What is drawn across `held` and over the last of the table's surface laid under all of it.
    fn words_over(&self, held: Rect) -> Vec<String> {
        let ground = Some(crate::shared::surface().into());
        let mut words = Vec::new();
        telar::backend::for_each_with_matrix(&self.stage.tree.commands(), |command, matrix| {
            let drawn = |rect: Rect| telar::backend::transform_clip_rect(matrix, rect);
            match command {
                telar::DrawCommand::Rect { rect, style } if style.fill == ground => {
                    let rect = drawn(*rect);
                    let across =
                        rect.x <= held.x + 0.5 && rect.x + rect.width >= held.x + held.width - 0.5;
                    let down = rect.y <= held.y + 0.5
                        && rect.y + rect.height >= held.y + held.height - 0.5;
                    if across && down {
                        words.clear();
                    }
                }
                telar::DrawCommand::Text { text, rect, .. } => {
                    let rect = drawn(*rect);
                    let across = rect.x < held.x + held.width && held.x < rect.x + rect.width;
                    let down = rect.y < held.y + held.height && held.y < rect.y + rect.height;
                    if across && down {
                        words.push(text.to_string());
                    }
                }
                _ => {}
            }
        });
        words
    }

    /// Scrolls sideways by `x` px, onward in the way the table is read.
    fn scroll(&mut self, x: f32) {
        let way = match telar::use_direction() {
            Direction::Ltr => -1.0,
            Direction::Rtl => 1.0,
        };
        self.stage.send(Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: x * way, y: 0.0 },
            x: 320.0,
            y: 60.0,
            delivery: Delivery::Direct,
        });
        telar::testing::settle_motion();
        self.stage.settle();
    }

    fn headers(&self) -> Vec<String> {
        self.stage.names(Role::ColumnHeader)
    }

    /// Where the cell `role` called `name` starts and ends across, from the edge a line is read from.
    fn across(&self, role: Role, name: &str) -> (f32, f32) {
        let rect = self.stage.node(role, name).rect;
        match telar::use_direction() {
            Direction::Ltr => (rect.x, rect.x + rect.width),
            Direction::Rtl => (640.0 - rect.x - rect.width, 640.0 - rect.x),
        }
    }

    fn status(&self) -> String {
        let said = self.stage.names(Role::Status).into_iter();
        said.filter(|said| !said.is_empty()).collect()
    }
}

/// A column pinned stays at its edge with its cells while the others scroll under it, at either edge and the way the table is read, in both forms of the table.
#[test]
fn a_pinned_column_stays_at_its_edge_while_the_others_scroll() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for (walked, cell) in [(Walked::Rows, Role::GridCell), (Walked::Read, Role::Cell)] {
            let mut table = Pinned::of(walked, direction, pins(&["kind"], &["name"]));
            assert_eq!(table.headers(), ["Kind", "Size", "Name"]);
            let (start, end) = match direction {
                Direction::Ltr => (0.0, 640.0 - lane()),
                Direction::Rtl => (lane(), 640.0),
            };
            let held = |table: &Pinned| {
                assert_eq!(
                    table.across(Role::ColumnHeader, "Kind"),
                    (start, start + 100.0)
                );
                assert_eq!(table.across(cell.clone(), "Rust"), (start, start + 100.0));
                assert_eq!(table.across(Role::ColumnHeader, "Name"), (end - 120.0, end));
                assert_eq!(table.across(cell.clone(), "beta.txt"), (end - 120.0, end));
            };
            held(&table);
            let (from, _) = table.across(cell.clone(), "12");
            table.scroll(200.0);
            held(&table);
            assert_eq!(table.across(cell.clone(), "12").0, from - 200.0);
        }
    }
}

/// A header's menu pins its column at either edge, inside those pinned there, and lets go of it to where it stood, the keyboard staying on the header; the application hears the pins and a reader where the column stands.
#[test]
fn the_menu_of_a_header_pins_its_column() {
    let mut table = Pinned::of(Walked::Rows, Direction::Ltr, pins(&["kind"], &[]));
    let ask = |table: &mut Pinned, item: &str| {
        table.stage.secondary_click(Role::ColumnHeader, "Name");
        table.stage.click(Role::MenuItem, item);
    };
    ask(&mut table, "Pin to start");
    assert_eq!(table.headers(), ["Kind", "Name", "Size"]);
    assert_eq!(table.status(), "Name pinned to the start, column 2 of 3");
    assert_eq!(
        table.stage.at(),
        Some((Role::ColumnHeader, "Name".to_string()))
    );
    ask(&mut table, "Pin to end");
    assert_eq!(table.headers(), ["Kind", "Size", "Name"]);
    table.stage.secondary_click(Role::ColumnHeader, "Name");
    assert!(
        !table
            .stage
            .names(Role::MenuItem)
            .contains(&"Pin to end".to_string())
    );
    table.stage.click(Role::MenuItem, "Unpin");
    assert_eq!(table.headers(), ["Kind", "Name", "Size"]);
    assert_eq!(table.status(), "Name unpinned, column 2 of 3");
    let header = table.stage.node(Role::ColumnHeader, "Name").rect;
    assert!(header.x >= 100.0 && header.x + header.width <= 640.0);
    assert_eq!(
        *table.heard.borrow(),
        [
            pins(&["kind", "name"], &[]),
            pins(&["kind"], &["name"]),
            pins(&["kind"], &[])
        ]
    );
}

/// The cursor walking to a cell scrolled under a pinned column brings it whole beside it, and walking to the pinned one moves nothing.
#[test]
fn a_cell_under_a_pinned_column_is_revealed_whole_as_the_cursor_reaches_it() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let columns = vec![
            Col::new("name", "Name").fixed(160.0),
            Col::new("size", "Size").fixed(440.0),
            Col::new("kind", "Kind").fixed(440.0),
        ];
        let pinned = pins(&["name"], &[]);
        let mut table = Pinned::holding(files, Walked::Rows, direction, columns, pinned);
        table.stage.focus(Role::Grid);
        let (onward, back) = match direction {
            Direction::Ltr => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
            Direction::Rtl => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        };
        table.stage.key(NamedKey::End);
        table.stage.key(back.clone());
        let inner = table.across(Role::GridCell, "beta.txt").1;
        assert_eq!(table.across(Role::GridCell, "12").0, inner, "{direction:?}");
        table.stage.key(onward);
        let (from, to) = table.across(Role::GridCell, "Text");
        assert!(from >= inner && to <= 640.0, "{from} to {to}");
        table.stage.key(NamedKey::Home);
        assert_eq!(table.across(Role::GridCell, "Text"), (from, to));
    }
}

/// Where the columns pinned would take more than half the view the innermost scroll with the others, and are held again once it is wider, the pins bound staying as they are.
#[test]
fn a_narrow_view_lets_the_innermost_pins_go() {
    let bound = pins(&["name"], &["kind"]);
    let mut table = Pinned::of(Walked::Rows, Direction::Ltr, bound.clone());
    let resize = |table: &mut Pinned, width: u32| {
        table
            .stage
            .send(Event::WindowResized { width, height: 480 });
        table.stage.settle();
    };
    resize(&mut table, 400);
    table.scroll(80.0);
    assert_eq!(table.stage.node(Role::ColumnHeader, "Name").rect.x, -80.0);
    let kind = table.stage.node(Role::ColumnHeader, "Kind").rect;
    assert_eq!(kind.x + kind.width, 400.0 - lane());
    resize(&mut table, 640);
    assert_eq!(table.stage.node(Role::ColumnHeader, "Name").rect.x, 0.0);
    assert_eq!(table.pinned.peek(), bound);
}

/// A column pinned at the end is resized from its start, where its edge is, and the one outside it pushes those inside.
#[test]
fn a_column_pinned_at_the_end_widens_from_its_start() {
    let mut table = Pinned::of(Walked::Rows, Direction::Ltr, pins(&[], &["name", "kind"]));
    let (x, y) = center(table.stage.node(Role::Splitter, "Resize Kind column").rect);
    for event in [press(x, y), moved(x - 30.0, y), release(x - 30.0, y)] {
        table.stage.send(event);
    }
    let end = 640.0 - lane();
    assert_eq!(table.across(Role::ColumnHeader, "Kind"), (end - 130.0, end));
    assert_eq!(
        table.across(Role::ColumnHeader, "Name"),
        (end - 250.0, end - 130.0)
    );
}

/// Columns pinned at an edge are moved among themselves, by their headers' menus and by dragging them, and no column is moved into them or out.
#[test]
fn a_pinned_column_moves_among_those_pinned_beside_it() {
    let mut table = Pinned::of(Walked::Rows, Direction::Ltr, pins(&["name", "kind"], &[]));
    table.stage.secondary_click(Role::ColumnHeader, "Kind");
    assert!(!table.stage.node(Role::MenuItem, "Move after").enabled);
    table.stage.click(Role::MenuItem, "Move before");
    assert_eq!(table.headers(), ["Kind", "Name", "Size"]);
    let (x, y) = center(table.stage.node(Role::ColumnHeader, "Kind").rect);
    for event in [press(x, y), moved(500.0, y), release(500.0, y)] {
        table.stage.send(event);
    }
    assert_eq!(table.headers(), ["Kind", "Name", "Size"]);
    for event in [press(x, y), moved(x + 130.0, y), release(x + 130.0, y)] {
        table.stage.send(event);
    }
    assert_eq!(table.headers(), ["Name", "Kind", "Size"]);
    assert_eq!(
        *table.heard.borrow(),
        [pins(&["kind", "name"], &[]), pins(&["name", "kind"], &[])]
    );
}

/// A stroke that chooses cells takes the pinned column it is over, and not the one scrolled under it.
#[test]
fn a_stroke_over_a_pinned_column_chooses_its_cells() {
    let mut table = Pinned::of(Walked::Cells, Direction::Ltr, pins(&["name"], &[]));
    table.scroll(300.0);
    let (x, y) = center(table.stage.node(Role::GridCell, "beta.txt").rect);
    let to = center(table.stage.node(Role::GridCell, "Alpha.rs").rect).1;
    for event in [press(x, y), moved(x, to), release(x, to)] {
        table.stage.send(event);
    }
    let range = CellRange::new(
        CellSpan::Between("b".into(), "a".into()),
        CellSpan::Between("name", "name"),
    );
    assert_eq!(table.chosen.peek().ranges(), [range]);
}

/// In a terminal a pinned column is held at a whole cell, its cells under its header.
#[test]
fn pinned_columns_stand_on_whole_cells_of_a_terminal() {
    on_whole_cells(|| {
        let mut table = Pinned::of(Walked::Rows, Direction::Ltr, pins(&["kind"], &["name"]));
        table.scroll(200.0);
        for (header, cell) in [("Kind", "Text"), ("Name", "beta.txt")] {
            let header = table.across(Role::ColumnHeader, header);
            assert_eq!(header, table.across(Role::GridCell, cell));
            assert_eq!((header.0 % 8.0, header.1 % 8.0), (0.0, 0.0), "{header:?}");
        }
        assert_eq!(table.across(Role::ColumnHeader, "Kind").0, 0.0);
    });
}

/// What scrolls under a pinned column does not show through it: nothing but what its cells say is drawn over the ground each stands on.
#[test]
fn nothing_scrolled_under_a_pinned_column_shows_through_it() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for (walked, cell) in [
            (Walked::Rows, Role::GridCell),
            (Walked::Cells, Role::GridCell),
            (Walked::Read, Role::Cell),
        ] {
            let mut table = Pinned::of(walked, direction, pins(&["kind"], &["name"]));
            table.scroll(200.0);
            for (role, name) in [
                (Role::ColumnHeader, "Kind"),
                (Role::ColumnHeader, "Name"),
                (cell.clone(), "Rust"),
                (cell, "beta.txt"),
            ] {
                let held = table.stage.node(role, name).rect;
                assert_eq!(table.words_over(held), [name], "{direction:?}");
            }
        }
    }
}
