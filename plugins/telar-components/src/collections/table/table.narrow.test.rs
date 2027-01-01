use std::collections::HashSet;

use super::*;
use crate::{Aggregate, NarrowPlace, TableRowPanelProps, table_row_panel};

const PHONE: u32 = 360;
const WIDE: u32 = 800;

/// A file by its name, its kind, when it changed and its size.
type File = (&'static str, &'static str, u32, u32);

fn some_files() -> Vec<File> {
    vec![
        ("report", "Text", 3, 20),
        ("photo", "Image", 9, 100),
        ("script", "", 5, 7),
    ]
}

fn numbered(count: u32) -> Vec<File> {
    let named = |at: u32| -> &'static str { Box::leak(format!("file {at}").into_boxed_str()) };
    (0..count).map(|at| (named(at), "Text", at, at)).collect()
}

/// What draws a row its own way, built for the name of the file.
type Card = fn(&'static str) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>;

/// How a test's table of files is written.
#[derive(Clone, Copy)]
struct Written {
    /// Whether its columns say where they stand on a narrow surface.
    placed: bool,
    card: Option<Card>,
    panels: bool,
    walked: bool,
    totals: bool,
    page_size: Option<usize>,
    label: &'static str,
    label_hidden: bool,
}

const PLACED: Written = Written {
    placed: true,
    card: None,
    panels: false,
    walked: true,
    totals: false,
    page_size: None,
    label: "Files",
    label_hidden: false,
};

fn of_files(written: Written, files: Vec<File>) -> TableContent<Arc<str>, &'static str> {
    following(written, signal(files))
}

fn following(written: Written, files: RwSignal<Vec<File>>) -> TableContent<Arc<str>, &'static str> {
    markup(move |table| {
        let columns = [
            ("size", "Size", Some(NarrowPlace::End)),
            ("name", "Name", Some(NarrowPlace::Main)),
            ("kind", "Kind", Some(NarrowPlace::Details)),
            ("day", "Day", Some(NarrowPlace::Details)),
            ("owner", "Owner", None),
        ];
        for (key, label, narrow) in columns {
            let column = TableColumnProps::props()
                .key(key)
                .label(label)
                .heads_rows(key == "name")
                .sortable(key != "owner")
                .groupable(key == "kind");
            let column = match key {
                "size" => column
                    .aggregate(Aggregate::Sum)
                    .aggregate_text(|size| match size {
                        CellValue::Number(size) => format!("{size} MB"),
                        _ => String::new(),
                    }),
                _ => column.aggregate_text(|_| String::new()),
            };
            match narrow.filter(|_| written.placed) {
                Some(place) => MarkupCall::call(table, column.narrow(place).build(), table_column)?,
                None => MarkupCall::call(table, column.build(), table_column)?,
            }
        }
        MarkupEach::each(
            table,
            move || files.get(),
            |file: &File| Arc::<str>::from(file.0),
            move |rows, file| {
                let (name, kind, day, size) = file.peek();
                let cells: RowContent<Arc<str>, &'static str> = markup(move |cells| {
                    let texts = [
                        ("size", size.to_string()),
                        ("name", name.to_string()),
                        ("kind", kind.to_string()),
                        ("day", format!("day {day}")),
                        ("owner", format!("owner of {name}")),
                    ];
                    for (column, text) in texts {
                        let props = CellProps::props().column(column).text(text);
                        MarkupCall::call(cells, props.build(), cell)?;
                    }
                    if written.panels {
                        let said = Children::new(move || {
                            let about = move || format!("About {name}");
                            let said = Text::declaring(about, LayoutStyle::new(), |text| text)?;
                            Ok(vec![box_item(said)])
                        });
                        let panel = TableRowPanelProps::props().children(said);
                        MarkupCall::call(cells, panel.build(), table_row_panel)?;
                    }
                    Ok(())
                });
                let row = TableRowProps::props().children(cells);
                match written.card {
                    Some(card) => {
                        let drawn = Children::new(move || card(name));
                        MarkupCall::call(rows, row.narrow(drawn).build(), row_decl)
                    }
                    None => MarkupCall::call(rows, row.build(), row_decl),
                }
            },
            0.0,
        )
    })
}

/// A table of files in a window, `width` wide.
struct Listed {
    stage: Stage,
    sort: RwSignal<Vec<TableSort<&'static str>>>,
    groups: RwSignal<Vec<&'static str>>,
    chosen: RwSignal<Option<Arc<str>>>,
    opened: RwSignal<HashSet<Arc<str>>>,
    acted: Rc<RefCell<Vec<Arc<str>>>>,
    page: RwSignal<usize>,
}

impl Listed {
    fn new(written: Written, files: Vec<File>, width: u32) -> Self {
        let (sort, groups, chosen) = (signal(Vec::new()), signal(Vec::new()), signal(None));
        let (opened, page) = (signal(HashSet::new()), signal(1));
        let acted = Rc::<RefCell<Vec<Arc<str>>>>::default();
        let acts = Rc::clone(&acted);
        let stage = Stage::new(move || {
            telar::set_direction(Direction::Ltr);
            let props = TableProps::props()
                .children(of_files(written, files))
                .sort(sort)
                .groups(groups)
                .expanded(opened)
                .totals(written.totals)
                .label(written.label)
                .label_hidden(written.label_hidden);
            let walks = move |id| acts.borrow_mut().push(id);
            let item = match (written.walked, written.page_size) {
                (false, _) => table(props.build()),
                (true, None) => table(props.selection(chosen).on_activate(walks).build()),
                (true, Some(size)) => table(
                    props
                        .selection(chosen)
                        .on_activate(walks)
                        .page(page)
                        .page_size(size)
                        .build(),
                ),
            };
            item.expect("the table builds")
        });
        let mut listed = Self {
            stage,
            sort,
            groups,
            chosen,
            opened,
            acted,
            page,
        };
        listed.widen_to(width);
        listed
    }

    fn widen_to(&mut self, width: u32) {
        telar::backend::set_surface_size(telar::Size::new(width as f32, 480.0));
        self.stage.send(Event::WindowResized { width, height: 480 });
    }

    /// Everything written, in the order it is drawn.
    fn drawn(&self) -> Vec<String> {
        let commands = self.stage.tree.commands();
        let texts = commands.iter().filter_map(text_of);
        texts.filter(|text| !text.is_empty()).collect()
    }

    /// What each row says a reader, by the column each of its cells is in.
    fn heard(&self) -> Vec<Vec<(String, String)>> {
        let nodes = self.stage.read();
        let headers = self.stage.names(Role::ColumnHeader);
        let is_cell =
            |node: &AccessNode| matches!(node.role, Role::GridCell | Role::Cell | Role::RowHeader);
        let of_row = |at: usize| {
            let cells = nodes
                .iter()
                .filter(|node| node.parent == Some(at) && is_cell(node));
            let cells = Vec::from_iter(cells.map(|node| node.name.clone()));
            assert_eq!(cells.len(), headers.len(), "a cell for each column");
            headers.iter().cloned().zip(cells).collect()
        };
        let rows = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.role == Role::Row);
        rows.skip(1).map(|(at, _)| of_row(at)).collect()
    }

    fn sorted(&self) -> Vec<(&'static str, SortDirection)> {
        let sort = self.sort.peek().into_iter();
        sort.map(|sort| (sort.column, sort.direction)).collect()
    }
}

fn text_of(command: &telar::DrawCommand) -> Option<String> {
    match command {
        telar::DrawCommand::Text { text, .. } => Some(text.trim().to_string()),
        _ => None,
    }
}

const ORDERS: &str = "Sort";

#[test]
fn a_row_of_a_list_says_what_it_is_its_details_and_one_value_and_draws_no_other() {
    for walked in [true, false] {
        let listed = Listed::new(Written { walked, ..PLACED }, some_files(), PHONE);
        assert_eq!(
            listed.drawn(),
            [
                "Files", ORDERS, "report", "Text", "·", "day 3", "20", "photo", "Image", "·",
                "day 9", "100", "script", "day 5", "7"
            ],
            "no header, no owner, and no dot beside the kind a file has none of"
        );
    }
}

#[test]
fn a_list_under_a_title_of_the_application_draws_none_and_is_still_named() {
    let written = Written {
        label_hidden: true,
        ..PLACED
    };
    let listed = Listed::new(written, some_files(), PHONE);
    assert_eq!(listed.drawn()[..2], [ORDERS, "report"]);
    assert_eq!(listed.stage.names(Role::Grid), ["Files"]);
}

#[test]
fn a_list_reads_as_the_table_it_is_with_every_cell_under_its_column() {
    for (walked, role) in [(true, Role::Grid), (false, Role::Table)] {
        let listed = Listed::new(Written { walked, ..PLACED }, some_files(), PHONE);
        assert_eq!(listed.stage.names(role), ["Files"]);
        assert_eq!(
            listed.heard()[0],
            named_cells(&[
                ("Name", "report"),
                ("Kind", "Text"),
                ("Day", "day 3"),
                ("Size", "20"),
                ("Owner", "owner of report"),
            ])
        );
        assert_eq!(listed.heard().len(), 3);
        assert_eq!(
            listed.stage.names(Role::Row)[1..],
            ["report", "photo", "script"]
        );
    }
}

#[test]
fn a_header_of_a_list_still_says_which_way_it_sorts() {
    let listed = Listed::new(PLACED, some_files(), PHONE);
    listed.sort.set(vec![TableSort {
        column: "day",
        direction: SortDirection::Descending,
    }]);
    listed.stage.settle();
    let header = listed.stage.node(Role::ColumnHeader, "Day");
    assert_eq!(header.sort, Some(SortDirection::Descending));
    assert_eq!(
        listed.stage.names(Role::Row)[1..],
        ["photo", "script", "report"]
    );
}

/// A table whose columns say nothing of a narrow surface stays one, header and every column with it, and has no button over it.
#[test]
fn a_table_that_says_nothing_of_a_narrow_surface_is_drawn_there_as_anywhere() {
    let written = Written {
        placed: false,
        ..PLACED
    };
    let mut listed = Listed::new(written, some_files(), WIDE);
    let wide = (listed.drawn(), listed.heard());
    listed.widen_to(PHONE);
    assert_eq!((listed.drawn(), listed.heard()), wide);
    assert_eq!(listed.stage.names(Role::Button), Vec::<String>::new());
}

#[test]
fn the_button_over_a_list_says_what_orders_the_rows_and_its_menu_changes_it() {
    let mut listed = Listed::new(PLACED, some_files(), PHONE);
    listed.stage.focus(Role::Button);
    assert_eq!(listed.stage.at(), Some((Role::Button, "Sort".to_string())));

    listed.stage.key(NamedKey::Enter);
    assert_eq!(
        listed.stage.names(Role::MenuItem),
        ["Name", "Kind", "Day", "Size"],
        "every column that orders the rows, as a row shows them"
    );
    for key in [
        NamedKey::End,
        NamedKey::ArrowUp,
        NamedKey::ArrowRight,
        NamedKey::ArrowDown,
        NamedKey::Enter,
    ] {
        listed.stage.key(key);
    }
    assert_eq!(listed.sorted(), [("day", SortDirection::Descending)]);
    assert_eq!(
        listed.stage.names(Role::Row)[1..],
        ["photo", "script", "report"]
    );
    let button = (Role::Button, "Sort: Day".to_string());
    assert_eq!(listed.stage.at(), Some(button.clone()));
    let described = listed.stage.node(Role::Button, "Sort: Day").description;
    assert!(
        described
            .as_deref()
            .is_some_and(|said| said.contains("descending")),
        "{described:?}"
    );

    listed.stage.key(NamedKey::Enter);
    listed.stage.key(NamedKey::End);
    listed.stage.key(NamedKey::ArrowUp);
    listed.stage.key(NamedKey::ArrowRight);
    listed.stage.click(Role::MenuItem, "Stop sorting");
    assert_eq!(listed.sorted(), []);
    assert_eq!(listed.stage.at(), Some((Role::Button, "Sort".to_string())));
}

#[test]
fn a_list_groups_its_rows_from_the_same_menu_and_opens_and_shuts_each_group() {
    let mut listed = Listed::new(PLACED, some_files(), PHONE);
    listed.stage.click(Role::Button, ORDERS);
    listed.stage.click(Role::MenuItem, "Kind");
    listed.stage.click(Role::MenuItem, "Group by this column");
    assert_eq!(listed.groups.peek(), ["kind"]);
    let rows = |listed: &Listed| listed.stage.names(Role::TreeRow)[1..].to_vec();
    let all = rows(&listed);
    assert!(all.iter().any(|row| row == "photo"), "{all:?}");
    assert_eq!(all.len(), 6, "three groups and a row in each: {all:?}");

    listed.stage.focus(Role::TreeGrid);
    listed.stage.key(NamedKey::ArrowLeft);
    assert_eq!(rows(&listed).len(), 5);
    listed.stage.key(NamedKey::ArrowRight);
    assert_eq!(rows(&listed).len(), 6);
}

#[test]
fn the_last_row_of_a_list_sums_it_up_at_its_end() {
    let written = Written {
        totals: true,
        ..PLACED
    };
    let listed = Listed::new(written, some_files(), PHONE);
    assert!(listed.drawn().contains(&"127 MB".to_string()));
    let rows = listed.heard();
    assert_eq!(rows.len(), 4);
    let sizes = Vec::from_iter(rows[3].iter().filter(|(column, _)| column == "Size"));
    assert_eq!(sizes, [&("Size".to_string(), "127 MB".to_string())]);
}

#[test]
fn a_press_anywhere_on_a_row_of_a_list_chooses_it_and_two_open_it() {
    let mut listed = Listed::new(PLACED, some_files(), PHONE);
    let row = listed.stage.node(Role::Row, "photo").rect;
    let (x, y) = (f64::from(row.x + row.width - 2.0), f64::from(row.y + 2.0));
    listed.stage.send(press(x, y));
    listed.stage.send(release(x, y));
    assert_eq!(listed.chosen.peek().as_deref(), Some("photo"));
    listed.stage.send(counted_press(x, y, PressCount::TWO));
    listed.stage.send(release(x, y));
    assert_eq!(*listed.acted.borrow(), [Arc::from("photo")]);
}

/// With no header to walk to, the rows go round from the first to the last, and the arrows across walk the cells a row draws and no other.
#[test]
fn the_keyboard_walks_what_a_list_draws_and_never_a_header() {
    let mut listed = Listed::new(PLACED, some_files(), PHONE);
    listed.stage.focus(Role::Grid);
    let at = |listed: &Listed| listed.stage.at().expect("a cell").1;
    assert_eq!(at(&listed), "report");
    listed.stage.key(NamedKey::ArrowUp);
    assert_eq!(at(&listed), "script");
    listed.stage.key(NamedKey::ArrowDown);
    assert_eq!(at(&listed), "report");
    let mut across = Vec::new();
    for _ in 0..3 {
        listed.stage.key(NamedKey::ArrowRight);
        across.push(at(&listed));
    }
    assert_eq!(across, ["Text", "day 3", "20"]);
    listed.stage.key(NamedKey::Enter);
    assert_eq!(*listed.acted.borrow(), [Arc::from("report")]);
    for (away, back) in [
        (Key::Named(NamedKey::End), Key::Named(NamedKey::Home)),
        (Key::Named(NamedKey::PageDown), Key::Named(NamedKey::PageUp)),
    ] {
        let corner = match back {
            Key::Named(NamedKey::Home) => ctrl(),
            _ => plain(),
        };
        listed.stage.chord(away, corner);
        listed.stage.chord(back, corner);
        let row = listed.stage.names(Role::Row)[1].clone();
        assert_eq!(row, "report");
        assert_ne!(listed.stage.at().expect("a cell").0, Role::ColumnHeader);
        listed.acted.borrow_mut().clear();
        listed.stage.key(NamedKey::Enter);
        assert_eq!(*listed.acted.borrow(), [Arc::from("report")]);
    }
}

#[test]
fn a_table_becomes_a_list_and_one_again_keeping_its_row_chosen_and_the_keyboard_on_its_cell() {
    let mut listed = Listed::new(PLACED, some_files(), WIDE);
    listed.stage.click(Role::GridCell, "day 9");
    listed.stage.focus(Role::Grid);
    let at = (Role::GridCell, "day 9".to_string());
    assert_eq!(listed.stage.at(), Some(at.clone()));
    for width in [PHONE, WIDE] {
        listed.widen_to(width);
        assert_eq!(listed.stage.at(), Some(at.clone()), "{width} wide");
        assert_eq!(listed.chosen.peek().as_deref(), Some("photo"));
    }
}

/// A cell a list does not draw gives the keyboard to the row's own.
#[test]
fn the_keyboard_on_a_cell_a_list_does_not_draw_stays_on_its_row() {
    let mut listed = Listed::new(PLACED, some_files(), WIDE);
    listed.stage.click(Role::GridCell, "owner of photo");
    listed.stage.focus(Role::Grid);
    listed.widen_to(PHONE);
    let (_, name) = listed.stage.at().expect("a cell");
    assert!(
        ["photo", "Image", "day 9", "100"].contains(&&*name),
        "{name}"
    );
}

#[test]
fn the_keyboard_on_a_header_goes_to_the_first_row_a_list_shows() {
    let mut listed = Listed::new(PLACED, some_files(), WIDE);
    listed.stage.focus(Role::Grid);
    listed.stage.key(NamedKey::ArrowUp);
    assert_eq!(
        listed.stage.at().map(|(role, _)| role),
        Some(Role::ColumnHeader)
    );
    listed.widen_to(PHONE);
    listed.stage.key(NamedKey::Enter);
    assert_eq!(*listed.acted.borrow(), [Arc::from("report")]);
}

/// The row at the top of the view stays there however tall rows come to stand.
#[test]
fn a_table_scrolled_far_shows_the_same_rows_as_it_becomes_a_list_and_back() {
    let mut listed = Listed::new(PLACED, numbered(400), WIDE);
    listed.stage.focus(Role::Grid);
    for _ in 0..12 {
        listed.stage.key(NamedKey::PageDown);
    }
    let (_, at) = listed.stage.at().expect("a cell");
    for width in [PHONE, WIDE, PHONE] {
        listed.widen_to(width);
        assert_eq!(listed.stage.at().map(|(_, name)| name), Some(at.clone()));
        let row = listed.stage.node(Role::GridCell, &at);
        let view = listed.stage.node(Role::Grid, "Files").rect;
        assert!(
            row.rect.y >= view.y && row.rect.y + row.rect.height <= view.y + view.height,
            "{width} wide: {:?} in {view:?}",
            row.rect
        );
    }
}

#[test]
fn the_keyboard_on_what_sorts_a_read_table_is_on_what_orders_the_list_and_back() {
    let written = Written {
        walked: false,
        ..PLACED
    };
    let mut listed = Listed::new(written, some_files(), WIDE);
    listed.stage.focus(Role::Button);
    listed.widen_to(PHONE);
    assert_eq!(listed.stage.at(), Some((Role::Button, "Sort".to_string())));
    listed.widen_to(WIDE);
    assert_eq!(listed.stage.at(), Some((Role::Button, "Size".to_string())));
}

#[test]
fn the_keyboard_on_what_orders_a_list_is_on_the_grid_once_it_is_wide() {
    let mut listed = Listed::new(PLACED, some_files(), PHONE);
    listed.stage.focus(Role::Button);
    listed.widen_to(WIDE);
    assert_eq!(
        listed.stage.at(),
        Some((Role::GridCell, "20".to_string())),
        "the first cell of the first row"
    );
}

#[test]
fn a_row_of_a_list_opens_what_it_holds_under_it() {
    let written = Written {
        panels: true,
        ..PLACED
    };
    let mut listed = Listed::new(written, some_files(), PHONE);
    assert!(!listed.drawn().contains(&"About report".to_string()));
    listed.stage.focus(Role::TreeGrid);
    listed.stage.key(NamedKey::ArrowRight);
    assert!(listed.opened.peek().contains("report"));
    assert!(listed.drawn().contains(&"About report".to_string()));
    listed.widen_to(WIDE);
    assert!(listed.drawn().contains(&"About report".to_string()));
}

#[test]
fn a_list_shows_a_page_of_its_rows_at_a_time() {
    let written = Written {
        page_size: Some(2),
        ..PLACED
    };
    let mut listed = Listed::new(written, some_files(), PHONE);
    assert_eq!(listed.stage.names(Role::Row)[1..], ["report", "photo"]);
    listed.page.set(2);
    listed.stage.settle();
    assert_eq!(listed.stage.names(Role::Row)[1..], ["script"]);
    listed.widen_to(WIDE);
    assert_eq!(listed.stage.names(Role::Row)[1..], ["script"]);
}

thread_local! {
    static SHARED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn card_of(name: &'static str) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let said = move || format!("Card of {name}");
    let said = Text::declaring(said, LayoutStyle::new(), |text| text)?;
    let share = crate::button(
        crate::ButtonProps::props()
            .label("Share")
            .on_press(move |_| SHARED.with_borrow_mut(|shared| shared.push(name)))
            .build(),
    )?;
    Ok(vec![box_item(said), share])
}

/// Drawn by the application, a row is still one of the table: heard by its cells, chosen, and its controls worked from the grid.
#[test]
fn a_row_the_application_draws_is_heard_by_its_cells_and_its_controls_are_worked() {
    let written = Written {
        placed: false,
        card: Some(card_of),
        ..PLACED
    };
    let mut listed = Listed::new(written, some_files(), PHONE);
    let drawn = listed.drawn();
    assert!(drawn.contains(&"Card of photo".to_string()), "{drawn:?}");
    assert!(!drawn.contains(&"100".to_string()), "{drawn:?}");
    assert_eq!(
        listed.heard()[1],
        named_cells(&[
            ("Size", "100"),
            ("Name", "photo"),
            ("Kind", "Image"),
            ("Day", "day 9"),
            ("Owner", "owner of photo"),
        ])
    );

    listed.stage.focus(Role::Grid);
    listed.stage.key(NamedKey::ArrowDown);
    listed.stage.key(NamedKey::Enter);
    assert_eq!(SHARED.take(), ["photo"]);

    listed.widen_to(WIDE);
    let drawn = listed.drawn();
    assert!(!drawn.contains(&"Card of photo".to_string()), "{drawn:?}");
    assert!(drawn.contains(&"100".to_string()), "{drawn:?}");
}

/// Neither its header nor its edges offer to be pulled where no column asked for it.
#[test]
fn a_table_whose_columns_are_not_resizable_holds_no_handle_between_them() {
    let listed = Listed::new(PLACED, some_files(), WIDE);
    assert_eq!(listed.stage.names(Role::Splitter), Vec::<String>::new());
}

/// Whatever of a row is under the pointer, its words, the room between them or its edge, a press is one press on that row.
#[test]
fn a_press_on_any_part_of_a_row_of_a_list_is_heard_once() {
    let heard = Rc::<RefCell<Vec<Vec<Arc<str>>>>>::default();
    let hears = Rc::clone(&heard);
    let chosen = signal(Vec::<Arc<str>>::new());
    let mut stage = Stage::new(move || {
        telar::set_direction(Direction::Ltr);
        let files = TableProps::props()
            .children(of_files(PLACED, some_files()))
            .selection(chosen)
            .on_change(move |rows| hears.borrow_mut().push(rows))
            .label("Files");
        table(files.build()).expect("the table builds")
    });
    telar::backend::set_surface_size(telar::Size::new(PHONE as f32, 480.0));
    stage.send(Event::WindowResized {
        width: PHONE,
        height: 480,
    });
    let rows = ["report", "photo"].map(|name| stage.node(Role::Row, name).rect);
    for down in [0.1, 0.25, 0.5, 0.7, 0.9] {
        for along in (1..50).map(|step| step as f32 / 50.0) {
            for (row, name) in rows.iter().zip(["report", "photo"]) {
                let x = f64::from(row.x + row.width * along);
                let y = f64::from(row.y + row.height * down);
                stage.send(press(x, y));
                stage.send(release(x, y));
                let heard = heard.take();
                assert_eq!(heard, [vec![Arc::from(name)]], "{along} along, {down} down");
            }
        }
    }
}

/// A list with nothing in it has no header to hold the keyboard, so its own box wears the ring, and the first key once rows arrive works the first of them.
#[test]
fn the_keyboard_on_an_empty_list_waits_for_its_rows() {
    let files = signal(Vec::<File>::new());
    let acted = Rc::<RefCell<Vec<Arc<str>>>>::default();
    let acts = Rc::clone(&acted);
    let mut stage = Stage::new(move || {
        telar::set_direction(Direction::Ltr);
        let files = TableProps::props()
            .children(following(PLACED, files))
            .on_activate(move |id| acts.borrow_mut().push(id))
            .label("Files");
        table(files.build()).expect("the table builds")
    });
    telar::backend::set_surface_size(telar::Size::new(PHONE as f32, 480.0));
    stage.settle();
    stage.focus(Role::Grid);
    stage.key(NamedKey::Enter);
    assert_eq!(*acted.borrow(), Vec::<Arc<str>>::new());
    files.set(some_files());
    stage.settle();
    stage.key(NamedKey::Enter);
    assert_eq!(*acted.borrow(), [Arc::from("report")]);
}
