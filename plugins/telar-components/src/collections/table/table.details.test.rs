use std::collections::HashSet;

use telar::testing::moved;

use super::*;
use crate::{TableRowPanelProps, table_row_panel};

/// What a row's panel holds, built for the row of a key.
type Shown = Rc<dyn Fn(&str) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>>;

fn height_of(height: f32) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let style = LayoutStyle::new().height(height).shrink(0.0);
    Ok(vec![box_item(Container::new(style, vec![])?)])
}

fn note() -> Shown {
    Rc::new(|key| {
        let said = format!("About {key}");
        Ok(vec![box_item(Text::declaring(
            move || said.clone(),
            LayoutStyle::new(),
            |text| text,
        )?)])
    })
}

/// A table whose rows each open to show a panel, the ones `has` admits.
struct Detailed {
    stage: Stage,
    open: RwSignal<HashSet<Arc<str>>>,
    page: RwSignal<usize>,
    chosen: RwSignal<Vec<Arc<str>>>,
}

/// How a test's table is walked.
#[derive(Clone, Copy, PartialEq)]
enum Walked {
    Read,
    Rows,
    Cells(RwSignal<crate::CellRanges<Arc<str>, &'static str>>),
}

fn rows_with(
    rows: Vec<Row>,
    shown: Shown,
    has: RwSignal<bool>,
) -> TableContent<Arc<str>, &'static str> {
    markup(move |table| {
        for column in columns() {
            column.declare(table)?;
        }
        let (rows, shown) = (rows.clone(), Rc::clone(&shown));
        MarkupEach::each(
            table,
            move || rows.clone(),
            |row: &Row| row.0.clone(),
            move |rows, row| {
                let (id, texts) = row.peek();
                let (shown, id) = (Rc::clone(&shown), id.to_string());
                let inside: RowContent<Arc<str>, &'static str> = markup(move |cells| {
                    for (column, text) in FILE_COLUMNS.into_iter().zip(&texts) {
                        let props = CellProps::props().column(column).text(text.clone());
                        MarkupCall::call(cells, props.build(), cell)?;
                    }
                    let (shown, id) = (Rc::clone(&shown), id.clone());
                    MarkupFlow::branch(
                        cells,
                        move || (has.get(), ()),
                        move |cells, _| {
                            if !has.get() {
                                return Ok(());
                            }
                            let (shown, id) = (Rc::clone(&shown), id.clone());
                            let held = Children::new(move || shown(&id));
                            let panel = TableRowPanelProps::props().children(held);
                            MarkupCall::call(cells, panel.build(), table_row_panel)
                        },
                    )
                });
                let props = TableRowProps::props().children(inside);
                MarkupCall::call(rows, props.build(), row_decl)
            },
            0.0,
        )
    })
}

impl Detailed {
    fn new(walked: Walked, direction: Direction, rows: Vec<Row>, shown: Shown) -> Self {
        Self::paged(walked, direction, rows, shown, None)
    }

    fn paged(
        walked: Walked,
        direction: Direction,
        rows: Vec<Row>,
        shown: Shown,
        per_page: Option<usize>,
    ) -> Self {
        Self::having(signal(true), walked, direction, rows, shown, per_page)
    }

    fn having(
        has: RwSignal<bool>,
        walked: Walked,
        direction: Direction,
        rows: Vec<Row>,
        shown: Shown,
        per_page: Option<usize>,
    ) -> Self {
        let (open, page, chosen) = (signal(HashSet::new()), signal(1), signal(Vec::new()));
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            let props = TableProps::props()
                .children(rows_with(rows, shown, has))
                .expanded(open)
                .label("Files");
            let item = match (walked, per_page) {
                (Walked::Read, _) => table(props.build()),
                (Walked::Rows, None) => table(props.selection(chosen).build()),
                (Walked::Rows, Some(size)) => {
                    table(props.selection(chosen).page(page).page_size(size).build())
                }
                (Walked::Cells(ranges), _) => table(props.cell_selection(ranges).build()),
            };
            item.expect("the table builds")
        });
        Self {
            stage,
            open,
            page,
            chosen,
        }
    }

    fn open(&mut self, keys: &[&str]) {
        self.open
            .set(keys.iter().map(|key| Arc::from(*key)).collect());
        telar::testing::settle_motion();
        self.stage.settle();
    }

    fn says(&self, text: &str) -> Option<Rect> {
        let nodes = self.stage.read().into_iter();
        let mut said = nodes.filter(|node| node.name.contains(text));
        said.next().map(|node| node.rect)
    }

    fn cell(&self, name: &str) -> Rect {
        let nodes = self.stage.read().into_iter();
        let mut cells = nodes
            .filter(|node| matches!(node.role, Role::GridCell | Role::Cell) && node.name == name);
        cells
            .next()
            .unwrap_or_else(|| panic!("a cell saying {name}"))
            .rect
    }
}

/// An open row shows its panel right under it, across every column and built only then, a panel under an `if` coming and going with what that reads and the mark with it, in both forms of the table and both directions.
#[test]
fn an_open_row_shows_its_panel_under_it_across_every_column() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for walked in [Walked::Read, Walked::Rows] {
            let has = signal(true);
            let mut table = Detailed::having(has, walked, direction, files(), note(), None);
            assert!(table.says("About").is_none());
            table.open(&["b"]);
            let panel = table.says("About b").expect("the panel shows");
            let (over, under) = (table.cell("beta.txt"), table.cell("Alpha.rs"));
            assert!(panel.y >= over.y + over.height && panel.y + panel.height <= under.y);
            let wide = table.stage.read().into_iter().any(|node| {
                matches!(node.role, Role::GridCell | Role::Cell)
                    && node.rect.y >= over.y + over.height
                    && node.rect.y < under.y
                    && node.rect.width >= 640.0 - 20.0
            });
            assert!(wide, "its cell is as wide as the table");
            has.set(false);
            table.stage.settle();
            assert!(table.says("About").is_none());
            assert!(table.cell("Alpha.rs").y < under.y);
        }
    }
}

/// The cursor walks from a row onto its panel and on to the next row in the column it was in; the arrow back along the line goes up to the row, which then shuts, and the other stays.
#[test]
fn the_cursor_walks_through_a_panel_in_its_column() {
    for (direction, onward, back) in [
        (Direction::Ltr, NamedKey::ArrowRight, NamedKey::ArrowLeft),
        (Direction::Rtl, NamedKey::ArrowLeft, NamedKey::ArrowRight),
    ] {
        let mut table = Detailed::new(Walked::Rows, direction, files(), note());
        table.open(&["b"]);
        table.stage.click(Role::GridCell, "12");
        let chosen = table.chosen.peek();
        table.stage.key(NamedKey::ArrowDown);
        assert!(
            table
                .stage
                .at()
                .is_some_and(|(_, name)| name.contains("About b"))
        );
        table.stage.key(NamedKey::Space);
        assert_eq!(table.chosen.peek(), chosen, "no row is chosen by its panel");
        table.stage.key(onward);
        table.stage.key(NamedKey::ArrowDown);
        assert_eq!(table.stage.at().map(|(_, name)| name).as_deref(), Some("9"));
        table.stage.key(NamedKey::ArrowUp);
        table.stage.key(back.clone());
        assert_eq!(
            table.stage.at().map(|(_, name)| name).as_deref(),
            Some("beta.txt")
        );
        table.stage.key(back);
        assert!(table.open.peek().is_empty());
    }
}

/// A field in a panel is entered from the grid with Enter and left with Escape, the cursor still on the panel.
#[test]
fn a_field_in_a_panel_is_entered_and_left() {
    let text = signal(String::new());
    let field: Shown = Rc::new(move |_| {
        let props = crate::TextInputProps::props().value(text).label("Note");
        Ok(vec![crate::text_input(props.build())?])
    });
    let mut table = Detailed::new(Walked::Rows, Direction::Ltr, files(), field);
    table.open(&["b"]);
    table.stage.click(Role::GridCell, "beta.txt");
    table.stage.key(NamedKey::ArrowDown);
    let focused = |table: &Detailed| {
        let nodes = table.stage.read().into_iter();
        nodes
            .filter(|node| node.focused)
            .map(|node| node.role)
            .next()
    };
    assert_eq!(focused(&table), Some(Role::TreeGrid));
    table.stage.key(NamedKey::Enter);
    assert_eq!(focused(&table), Some(Role::TextInput));
    table.stage.key(NamedKey::Escape);
    assert_eq!(focused(&table), Some(Role::TreeGrid));
    table.stage.key(NamedKey::ArrowDown);
    assert_eq!(
        table.stage.at().map(|(_, name)| name).as_deref(),
        Some("Alpha.rs")
    );
}

/// Panels taller than they were counted are measured as the view comes to them, and the row under the pointer stays there while those over it settle.
#[test]
fn panels_settle_their_heights_without_moving_the_row_in_view() {
    let rows: Vec<Row> = many(60);
    let keys: Vec<String> = rows.iter().map(|row| row.0.to_string()).collect();
    let tall: Shown = Rc::new(|_| height_of(130.0));
    let mut table = Detailed::new(Walked::Rows, Direction::Ltr, rows, tall);
    table.open(&keys.iter().map(String::as_str).collect::<Vec<_>>());
    table.stage.send(moved(100.0, 200.0));
    for _ in 0..12 {
        let before = table.stage.read();
        table.stage.send(Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: -90.0 },
            x: 100.0,
            y: 200.0,
            delivery: Delivery::Direct,
        });
        let now = table.stage.read();
        for node in before.iter().filter(|node| node.name.starts_with("Row ")) {
            let after = now
                .iter()
                .find(|now| now.name == node.name && now.role == node.role);
            if let Some(after) = after {
                assert_eq!(after.rect.y, node.rect.y - 90.0, "{}", node.name);
            }
        }
    }
}

/// A panel goes on the page of its row and takes no place of its own there.
#[test]
fn a_panel_stands_on_the_page_of_its_row() {
    let mut table = Detailed::paged(Walked::Rows, Direction::Ltr, files(), note(), Some(2));
    table.open(&["b", "a", "c"]);
    assert!(table.says("About b").is_some() && table.says("About a").is_some());
    assert!(table.says("gamma.png").is_none());
    table.page.set(2);
    table.stage.settle();
    assert!(table.says("About a").is_none() && table.says("About c").is_some());
}

/// A range of cells runs over a panel between its rows, choosing none of it, and the arrow that stretches it passes to the next row.
#[test]
fn a_range_of_cells_runs_past_a_panel() {
    let ranges = signal(crate::CellRanges::default());
    let mut table = Detailed::new(Walked::Cells(ranges), Direction::Ltr, files(), note());
    table.open(&["b"]);
    table.stage.click(Role::GridCell, "12");
    table.stage.shift(NamedKey::ArrowDown);
    let chosen: Vec<String> = table
        .stage
        .read()
        .into_iter()
        .filter(|node| node.role == Role::GridCell && node.toggled == Some(telar::Toggled::On))
        .map(|node| node.name)
        .collect();
    assert_eq!(chosen, ["12", "9"]);
}

/// On a terminal a panel starts and ends on whole cells and its row stays one line tall.
#[test]
fn a_panel_stands_on_whole_cells_on_a_terminal() {
    on_whole_cells(|| {
        let mut table = Detailed::new(Walked::Rows, Direction::Ltr, files(), note());
        table.open(&["b"]);
        let (over, panel) = (table.cell("beta.txt"), table.says("About b").unwrap());
        let under = table.cell("Alpha.rs");
        for edge in [over.y, panel.y, under.y] {
            assert_eq!(edge % 16.0, 0.0);
        }
        assert!(over.y < panel.y && panel.y < under.y);
    });
}

/// A row says what it opens to show once.
#[test]
fn a_row_with_two_panels_is_refused() {
    let rows = markup(|table| {
        Col::new("name", "Name").declare(table)?;
        let inside: RowContent<Arc<str>, &'static str> = markup(|cells| {
            for _ in 0..2 {
                MarkupCall::call(cells, TableRowPanelProps::props().build(), table_row_panel)?;
            }
            Ok(())
        });
        let row = TableRowProps::props().key(Arc::from("a")).children(inside);
        MarkupCall::call(table, row.build(), row_decl)
    });
    let refused = telar::testing::scoped(|| {
        table(TableProps::props().children(rows).label("Files").build()).err()
    });
    let said = refused
        .as_ref()
        .expect("two panels are refused")
        .to_string();
    assert!(said.contains("table_row_panel"), "{said}");
}
