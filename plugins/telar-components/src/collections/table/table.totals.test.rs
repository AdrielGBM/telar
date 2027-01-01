use crate::Aggregate;

use super::*;

/// A table of numbered files, whose last row says what their sizes come to.
struct Totaled {
    stage: Stage,
    rows: RwSignal<Vec<Row>>,
    page: RwSignal<usize>,
}

fn numbered(rows: RwSignal<Vec<Row>>) -> TableContent<Arc<str>, &'static str> {
    markup(move |table| {
        let name = TableColumnProps::props()
            .key("name")
            .label("Name")
            .sortable(true)
            .pinnable(true);
        MarkupCall::call(table, name.build(), table_column)?;
        let size = TableColumnProps::props()
            .key("size")
            .label("Size")
            .sortable(true)
            .aggregate(Aggregate::Sum);
        MarkupCall::call(table, size.build(), table_column)?;
        MarkupEach::each(
            table,
            move || rows.get(),
            |row: &Row| row.0.clone(),
            |rows, row| {
                let cells: RowContent<Arc<str>, &'static str> = markup(move |cells| {
                    for (at, column) in ["name", "size"].into_iter().enumerate() {
                        let text = Reactive::of(move || row.with(|row| row.1[at].clone()));
                        let props = CellProps::props().column(column).text(text);
                        MarkupCall::call(cells, props.build(), cell)?;
                    }
                    Ok(())
                });
                let row = TableRowProps::props().children(cells);
                MarkupCall::call(rows, row.build(), row_decl)
            },
            0.0,
        )
    })
}

impl Totaled {
    fn new(walked: bool, direction: Direction, count: usize, per_page: Option<usize>) -> Self {
        let (rows, page) = (signal(many(count)), signal(1));
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            let props = TableProps::props()
                .children(numbered(rows))
                .totals(true)
                .label("Files");
            let item = match (walked, per_page) {
                (false, _) => table(props.build()),
                (true, None) => table(props.on_activate(|_| {}).build()),
                (true, Some(size)) => {
                    table(props.on_activate(|_| {}).page(page).page_size(size).build())
                }
            };
            item.expect("the table builds")
        });
        Self { stage, rows, page }
    }

    /// What the row of totals says, and where it stands.
    fn totals(&self) -> (Vec<String>, Rect) {
        let nodes = self.stage.read();
        let at = nodes
            .iter()
            .position(|node| node.role == Role::Row && node.name == "Total")
            .expect("a row of totals");
        let cells = nodes.iter().filter(|node| node.parent == Some(at));
        (
            cells.map(|cell| cell.name.clone()).collect(),
            nodes[at].rect,
        )
    }

    /// The last row of the file's in view that is not under the totals.
    fn last_row(&self) -> Rect {
        let nodes = self.stage.read().into_iter();
        let mut rows = nodes.filter(|node| node.name.starts_with("Row "));
        let (_, totals) = self.totals();
        rows.rfind(|node| node.rect.y + node.rect.height <= totals.y + 0.5)
            .expect("a row over the totals")
            .rect
    }
}

/// The totals stay at the bottom of the view as the rows scroll and are sorted, and follow what the rows hold, in both forms of the table and both directions.
#[test]
fn the_totals_stay_last_and_follow_the_rows() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for walked in [true, false] {
            let mut table = Totaled::new(walked, direction, 100, None);
            let (said, stands) = table.totals();
            assert_eq!(said, ["Total", "4950"]);
            assert_eq!(stands.y + stands.height, 480.0);
            table.stage.send(Event::Scrolled {
                delta: telar::ScrollDelta::Pixels { x: 0.0, y: -700.0 },
                x: 100.0,
                y: 200.0,
                delivery: Delivery::Direct,
            });
            assert_eq!(table.totals().1, stands);
            table.stage.click(
                match walked {
                    true => Role::ColumnHeader,
                    false => Role::Button,
                },
                "Size",
            );
            assert_eq!(table.totals(), (said, stands));
            table.rows.update(|rows| rows[3].1[1] = "1003".to_string());
            table.stage.settle();
            assert_eq!(table.totals().0, ["Total", "5950"]);
            table.rows.update(|rows| rows.truncate(4));
            table.stage.settle();
            let (said, under) = table.totals();
            assert_eq!(said, ["Total", "1006"]);
            assert!(under.y < stands.y, "right under the last row");
        }
    }
}

/// The cursor goes on from the last row to the totals, without scrolling, and the row it comes back to stands clear of them.
#[test]
fn the_cursor_walks_onto_the_totals_and_the_rows_stop_clear_of_them() {
    let mut table = Totaled::new(true, Direction::Ltr, 100, None);
    table.stage.focus(Role::Grid);
    for _ in 0..30 {
        table.stage.key(NamedKey::ArrowDown);
    }
    let at = table.stage.at().map(|(_, name)| name).unwrap();
    assert_eq!(at, "Row 30");
    let (_, totals) = table.totals();
    let cell = table.stage.node(Role::GridCell, "Row 30").rect;
    assert!(cell.y + cell.height <= totals.y + 0.5);
    table.stage.chord(Key::Named(NamedKey::End), ctrl());
    assert_eq!(
        table.stage.at().map(|(_, name)| name).as_deref(),
        Some("4950")
    );
    table.stage.key(NamedKey::ArrowUp);
    assert_eq!(
        table.stage.at().map(|(_, name)| name).as_deref(),
        Some("99")
    );
    let last = table.last_row();
    assert!((last.y + last.height - totals.y).abs() <= 1.0);
}

/// They are of every row, those of the other pages too, and the last of the rows a reader counts.
#[test]
fn the_totals_are_of_every_page() {
    let table = Totaled::new(true, Direction::Ltr, 10, Some(4));
    for page in 1..=3 {
        table.page.set(page);
        table.stage.settle();
        assert_eq!(table.totals().0, ["Total", "45"]);
        let nodes = table.stage.read();
        let row = nodes
            .iter()
            .find(|node| node.role == Role::Row && node.name == "Total");
        let place = row.and_then(|row| row.position).expect("its place");
        assert_eq!(
            (place.position.get(), place.size.map(|size| size.get())),
            (12, Some(12)),
            "after the header and the ten rows"
        );
    }
}

/// A table with no rows has nothing to add up.
#[test]
fn a_table_with_no_rows_shows_no_totals() {
    let table = Totaled::new(true, Direction::Ltr, 0, None);
    assert!(!table.stage.names(Role::Row).contains(&"Total".to_string()));
}

/// On a terminal the totals are one line of whole cells at the bottom of the view.
#[test]
fn the_totals_stand_on_whole_cells_on_a_terminal() {
    on_whole_cells(|| {
        let (_, stands) = Totaled::new(true, Direction::Ltr, 100, None).totals();
        assert_eq!(stands.y % 16.0, 0.0);
        assert_eq!(stands.height % 16.0, 0.0);
        assert_eq!(stands.y + stands.height, 480.0);
    });
}

/// Under rows gathered in groups the totals stand beside the groups, which a reader counts on each level apart.
#[test]
fn the_totals_stand_beside_the_groups() {
    let mut stage = Stage::new(|| {
        let props = TableProps::props()
            .children(numbered(signal(many(3))))
            .groups(signal(vec!["size"]))
            .on_activate(|_| {})
            .totals(true)
            .label("Files");
        table(props.build()).expect("the table builds")
    });
    let places = |stage: &Stage| {
        let rows = stage.read().into_iter();
        let rows = rows.filter(|node| {
            let level = node.position.map(|place| place.level);
            node.role == Role::TreeRow && level == Some(NonZeroU32::MIN)
        });
        rows.map(|node| {
            let place = node.position.expect("its place");
            let size = place.size.expect("how many there are");
            (node.name, place.position.get(), size.get())
        })
        .collect::<Vec<_>>()
    };
    let beside = places(&stage);
    assert_eq!(beside.last(), Some(&("Total".to_string(), 4, 4)));
    assert!(beside.iter().all(|(_, _, size)| *size == 4), "{beside:?}");
    stage.focus(Role::TreeGrid);
    stage.key(NamedKey::ArrowLeft);
    assert_eq!(places(&stage), beside, "a group shut moves none of them");
}

/// The cell of the totals under the cursor is copied, and a range of cells stretched over them is of the rows alone.
#[test]
fn the_totals_are_copied_from_and_never_in_a_range() {
    crate::clipboard_support::install_thread_clipboard();
    let mut stage = Stage::new(|| {
        crate::test_support::keyboard(telar::KeyboardConvention::Pc);
        let props = TableProps::props()
            .children(numbered(signal(many(3))))
            .cell_selection(signal(crate::CellRanges::default()))
            .totals(true)
            .label("Files");
        table(props.build()).expect("the table builds")
    });
    let mut copied = |from: &str, to: &str| {
        stage.click(Role::GridCell, from);
        stage.send(Event::ModifiersChanged { modifiers: shift() });
        stage.click(Role::GridCell, to);
        stage.send(Event::ModifiersChanged {
            modifiers: telar::ModifiersState::default(),
        });
        crate::clipboard_support::take_copied();
        stage.chord(Key::Char('c'), ctrl());
        crate::clipboard_support::take_copied().map(|content| content.text)
    };
    assert_eq!(copied("3", "3").as_deref(), Some("3"));
    assert_eq!(copied("Row 1", "2").as_deref(), Some("Row 1\t1\nRow 2\t2"));
    assert_eq!(copied("Row 2", "3").as_deref(), Some("Row 2"));
}
