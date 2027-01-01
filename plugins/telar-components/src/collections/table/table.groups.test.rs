use std::collections::HashSet;

use crate::{Aggregate, GroupPath, RowsHandle};

use super::*;

type Path = GroupPath<&'static str>;

/// A file by its name, what it is, the year it was made in and its size, none where it is not known.
type Kept = (&'static str, &'static str, &'static str, Option<u32>);

fn kept() -> Vec<Kept> {
    vec![
        ("waltz", "Music", "2001", Some(30)),
        ("plan", "Text", "2002", Some(5)),
        ("ballad", "Music", "2002", None),
        ("letter", "Text", "2001", Some(7)),
        ("scrap", "", "2001", Some(1)),
        ("march", "Music", "2001", Some(10)),
    ]
}

/// A table of files gathered in groups, in a window.
struct Gathered {
    stage: Stage,
    files: RwSignal<Vec<Kept>>,
    groups: RwSignal<Vec<&'static str>>,
    heard: Rc<RefCell<Vec<Vec<&'static str>>>>,
    shut: RwSignal<HashSet<Path>>,
    sort: RwSignal<Vec<TableSort<&'static str>>>,
    chosen: RwSignal<Vec<Arc<str>>>,
    page: RwSignal<usize>,
    handle: RowsHandle<Arc<str>>,
}

fn of_files(files: RwSignal<Vec<Kept>>) -> TableContent<Arc<str>, &'static str> {
    markup(move |table| {
        for (key, label) in [("name", "Name"), ("kind", "Kind"), ("year", "Year")] {
            let column = TableColumnProps::props().key(key).label(label);
            let column = column.sortable(key != "year").groupable(key != "name");
            MarkupCall::call(table, column.build(), table_column)?;
        }
        let size = TableColumnProps::props()
            .key("size")
            .label("Size")
            .sortable(true)
            .aggregate(Aggregate::Sum)
            .aggregate_text(|size| match size {
                CellValue::Number(size) => format!("{size} MB"),
                _ => String::new(),
            });
        MarkupCall::call(table, size.build(), table_column)?;
        MarkupEach::each(
            table,
            move || files.get(),
            |file: &Kept| Arc::<str>::from(file.0),
            move |rows, file| {
                let cells: RowContent<Arc<str>, &'static str> = markup(move |cells| {
                    let texts: [(&'static str, fn(&Kept) -> String); 4] = [
                        ("name", |file| file.0.into()),
                        ("kind", |file| file.1.into()),
                        ("year", |file| file.2.into()),
                        ("size", |file| {
                            file.3.map_or_else(String::new, |size| size.to_string())
                        }),
                    ];
                    for (column, text) in texts {
                        let text = Reactive::of(move || file.with(text));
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

impl Gathered {
    fn by(groups: &[&'static str]) -> Self {
        Self::new(groups, true, Direction::Ltr, None)
    }

    fn new(
        groups: &[&'static str],
        walked: bool,
        direction: Direction,
        per_page: Option<usize>,
    ) -> Self {
        let (files, groups) = (signal(kept()), signal(groups.to_vec()));
        let (shut, sort) = (signal(HashSet::new()), signal(Vec::new()));
        let (chosen, page, handle) = (signal(Vec::new()), signal(1), RowsHandle::new());
        let goes = handle;
        let heard = Rc::<RefCell<Vec<Vec<_>>>>::default();
        let hears = Rc::clone(&heard);
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            let props = TableProps::props()
                .children(of_files(files))
                .groups(groups)
                .on_groups_change(move |groups| hears.borrow_mut().push(groups))
                .collapsed_groups(shut)
                .sort(sort)
                .handle(goes)
                .label("Files");
            let item = match (walked, per_page) {
                (false, _) => table(props.build()),
                (true, None) => table(props.selection(chosen).build()),
                (true, Some(size)) => {
                    table(props.selection(chosen).page(page).page_size(size).build())
                }
            };
            item.expect("the table builds")
        });
        Self {
            stage,
            files,
            groups,
            heard,
            shut,
            sort,
            chosen,
            page,
            handle,
        }
    }

    /// The first cell of each row under the header, in the order they stand.
    fn lines(&self) -> Vec<String> {
        let nodes = self.stage.read();
        let rows = nodes.iter().enumerate();
        let rows = rows.filter(|(_, node)| matches!(node.role, Role::TreeRow | Role::Row));
        rows.skip(1)
            .filter_map(|(at, _)| {
                let mut cells = nodes.iter().filter(|node| node.parent == Some(at));
                cells.next().map(|cell| cell.name.clone())
            })
            .collect()
    }

    /// What the row called `name` says in its last cell.
    fn size_of(&self, name: &str) -> String {
        let nodes = self.stage.read();
        let row = nodes
            .iter()
            .position(|node| matches!(node.role, Role::TreeRow | Role::Row) && node.name == name);
        let row = row.unwrap_or_else(|| panic!("a row called {name}"));
        let mut cells = nodes.iter().filter(|node| node.parent == Some(row));
        cells
            .next_back()
            .map(|cell| cell.name.clone())
            .unwrap_or_default()
    }

    fn status(&self) -> String {
        let said = self.stage.names(Role::Status).into_iter();
        said.filter(|said| !said.is_empty()).collect()
    }

    /// The rows of the menu of `column`'s header about groups, the menu left open.
    fn offered(&mut self, column: &str) -> Vec<String> {
        self.stage.secondary_click(Role::ColumnHeader, column);
        let rows = self.stage.names(Role::MenuItem).into_iter();
        rows.filter(|row| row.contains("roup")).collect()
    }

    fn at(&self) -> String {
        self.stage.at().map(|(_, name)| name).unwrap_or_default()
    }

    fn sorted_by(&mut self, column: &'static str, direction: SortDirection) {
        self.sort.set(vec![TableSort { column, direction }]);
        self.stage.settle();
    }
}

/// The rows stand under a row for each value of the column, what holds nothing last, each saying how many it holds and what their sizes come to, in both forms of the table.
#[test]
fn rows_are_gathered_under_what_they_hold() {
    for walked in [true, false] {
        let table = Gathered::new(&["kind"], walked, Direction::Ltr, None);
        assert_eq!(
            table.lines(),
            [
                "Music, 3 rows",
                "waltz",
                "ballad",
                "march",
                "Text, 2 rows",
                "plan",
                "letter",
                "No value, 1 row",
                "scrap"
            ]
        );
        assert_eq!(table.size_of("Music, 3 rows"), "40 MB");
        assert_eq!(table.size_of("No value, 1 row"), "1 MB");
    }
}

/// Groups of a second column stand inside those of the first, each level deeper and counted among those beside it.
#[test]
fn groups_stand_inside_groups() {
    let table = Gathered::by(&["kind", "year"]);
    assert_eq!(
        table.lines()[..7],
        [
            "Music, 3 rows",
            "2001, 2 rows",
            "waltz",
            "march",
            "2002, 1 row",
            "ballad",
            "Text, 2 rows"
        ]
    );
    let nodes = table.stage.read();
    let place = |name: &str| {
        let node = nodes
            .iter()
            .find(|node| node.role == Role::TreeRow && node.name == name);
        let place = node
            .and_then(|node| node.position)
            .expect("a row in its place");
        (
            place.level.get(),
            place.position.get(),
            place.size.map(|size| size.get()),
        )
    };
    assert_eq!(place("Text, 2 rows"), (1, 2, Some(3)));
    assert_eq!(place("2002, 1 row"), (2, 2, Some(2)));
    table.groups.set(vec![]);
    table.stage.settle();
    assert_eq!(table.lines()[..2], ["waltz", "plan"]);
}

/// The groups follow the sort: by what they hold where it is by their column, by what they come to where it is by one that adds up, and their rows by it among themselves.
#[test]
fn groups_are_sorted_by_what_they_hold_or_come_to() {
    let mut table = Gathered::by(&["kind"]);
    table.sorted_by("kind", SortDirection::Descending);
    assert_eq!(table.lines()[0], "Text, 2 rows");
    table.sorted_by("size", SortDirection::Ascending);
    assert_eq!(
        table.lines(),
        [
            "Text, 2 rows",
            "plan",
            "letter",
            "Music, 3 rows",
            "march",
            "waltz",
            "ballad",
            "No value, 1 row",
            "scrap"
        ]
    );
    table.sorted_by("name", SortDirection::Ascending);
    assert_eq!(table.lines()[..3], ["Music, 3 rows", "ballad", "march"]);
}

/// A press, Enter or Space on a group's row shuts it and opens it again, and so do the arrows along the line, the way the table is read; it is never chosen.
#[test]
fn a_group_is_shut_and_opened_by_its_row() {
    for (direction, onward, back) in [
        (Direction::Ltr, NamedKey::ArrowRight, NamedKey::ArrowLeft),
        (Direction::Rtl, NamedKey::ArrowLeft, NamedKey::ArrowRight),
    ] {
        let mut table = Gathered::new(&["kind"], true, direction, None);
        let music = HashSet::from([Path::new("kind", "Music")]);
        table.stage.click(Role::RowHeader, "Music, 3 rows");
        assert_eq!(table.shut.peek(), music);
        assert_eq!(table.lines()[..2], ["Music, 3 rows", "Text, 2 rows"]);
        for key in [NamedKey::Enter, NamedKey::Space] {
            table.stage.key(key.clone());
            assert!(table.shut.peek().is_empty());
            table.stage.key(key);
            assert_eq!(table.shut.peek(), music);
        }
        table.stage.key(onward);
        assert!(table.shut.peek().is_empty());
        table.stage.key(NamedKey::ArrowDown);
        assert_eq!(table.at(), "waltz");
        table.stage.key(back.clone());
        assert_eq!(table.at(), "Music, 3 rows");
        table.stage.key(back);
        assert_eq!(table.shut.peek(), music);
        assert!(table.chosen.peek().is_empty());
    }
}

/// A row whose value changes goes to its new group with the cursor on it, and what both groups say follows.
#[test]
fn a_row_goes_to_its_new_group_with_the_cursor_on_it() {
    let mut table = Gathered::by(&["kind"]);
    table.stage.click(Role::GridCell, "march");
    table
        .files
        .update(|files| files.iter_mut().find(|file| file.0 == "march").unwrap().1 = "Text");
    table.stage.settle();
    assert_eq!(table.at(), "march");
    assert_eq!(
        table.lines()[..7],
        [
            "Music, 2 rows",
            "waltz",
            "ballad",
            "Text, 3 rows",
            "plan",
            "letter",
            "march"
        ]
    );
    assert_eq!(table.size_of("Text, 3 rows"), "22 MB");
    assert_eq!(table.size_of("Music, 2 rows"), "30 MB");
}

/// A group shut over the cursor takes it to its own row, and one shut over a row gone to is opened for it.
#[test]
fn a_group_shut_over_a_row_is_opened_for_it_to_be_gone_to() {
    let mut table = Gathered::by(&["kind", "year"]);
    table.stage.click(Role::GridCell, "letter");
    let text = Path::new("kind", "Text");
    let shut = HashSet::from([text.clone(), text.inside("year", 2001.0)]);
    table.shut.set(shut);
    table.stage.settle();
    assert_eq!(table.at(), "Text, 2 rows");
    assert!(!table.lines().contains(&"letter".to_string()));
    table
        .handle
        .go_to(&"letter".into(), telar::RowAlign::Nearest, 0.0);
    table.stage.settle();
    assert!(table.shut.peek().is_empty());
    assert!(table.lines().contains(&"letter".to_string()));
}

/// Every row counts on a page, a group's own among them.
#[test]
fn a_group_s_row_takes_a_place_on_its_page() {
    let table = Gathered::new(&["kind"], true, Direction::Ltr, Some(4));
    assert_eq!(table.lines(), ["Music, 3 rows", "waltz", "ballad", "march"]);
    table.page.set(2);
    table.stage.settle();
    assert_eq!(
        table.lines(),
        ["Text, 2 rows", "plan", "letter", "No value, 1 row"]
    );
}

/// On a terminal the row over a group is one line of whole cells like the others.
#[test]
fn a_group_s_row_stands_on_whole_cells_on_a_terminal() {
    on_whole_cells(|| {
        let table = Gathered::by(&["kind"]);
        let rows = table.stage.read().into_iter();
        for row in rows.filter(|node| node.role == Role::TreeRow) {
            assert_eq!(row.rect.y % 16.0, 0.0, "{}", row.name);
            assert_eq!(row.rect.height % 16.0, 0.0, "{}", row.name);
        }
        assert_eq!(table.lines()[0], "Music, 3 rows");
    });
}

const GROUP: &str = "Group by this column";
const STOP: &str = "Stop grouping by this column";

/// A header's menu groups the rows by its column inside the groups there are, and stops grouping by it wherever it stands among them, the keyboard staying on the header, still shown; the application hears the columns and a reader what changed.
#[test]
fn the_menu_of_a_header_groups_by_its_column() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut table = Gathered::new(&[], true, direction, None);
        for (column, offered, lines, said) in [
            (
                "Kind",
                GROUP,
                ["Music, 3 rows", "waltz"],
                "Grouped by Kind, level 1",
            ),
            (
                "Year",
                GROUP,
                ["Music, 3 rows", "2001, 2 rows"],
                "Grouped by Year, level 2",
            ),
            (
                "Kind",
                STOP,
                ["2001, 4 rows", "waltz"],
                "No longer grouped by Kind",
            ),
            ("Year", STOP, ["waltz", "plan"], "No longer grouped by Year"),
        ] {
            assert_eq!(table.offered(column), [offered]);
            table.stage.click(Role::MenuItem, offered);
            assert_eq!(table.lines()[..2], lines);
            assert_eq!(table.status(), said);
            let header = (Role::ColumnHeader, column.to_string());
            assert_eq!(table.stage.at(), Some(header));
        }
        let heard = [vec!["kind"], vec!["kind", "year"], vec!["year"], vec![]];
        assert_eq!(*table.heard.borrow(), heard);
    }
}

/// From the keyboard alone: the menu of the header under the cursor groups the rows, and the arrows go on from that header to the first group.
#[test]
fn the_keyboard_groups_the_rows_from_a_header_and_walks_on() {
    let mut table = Gathered::by(&[]);
    table.stage.focus(Role::Grid);
    for key in [
        NamedKey::ArrowUp,
        NamedKey::ArrowRight,
        NamedKey::ContextMenu,
        NamedKey::End,
    ] {
        table.stage.key(key);
    }
    assert_eq!(table.at(), GROUP);
    table.stage.key(NamedKey::Enter);
    assert_eq!(table.groups.peek(), ["kind"]);
    assert_eq!(table.at(), "Kind");
    table.stage.key(NamedKey::ArrowLeft);
    table.stage.key(NamedKey::ArrowDown);
    assert_eq!(table.at(), "Music, 3 rows");
}

/// In a table that is read the menu groups the rows too, and gives the keyboard back to the button of its header.
#[test]
fn the_menu_groups_the_rows_of_a_table_that_is_read() {
    let mut table = Gathered::new(&[], false, Direction::Ltr, None);
    assert_eq!(table.offered("Kind"), [GROUP]);
    table.stage.click(Role::MenuItem, GROUP);
    assert_eq!(table.lines()[0], "Music, 3 rows");
    assert_eq!(table.stage.at(), Some((Role::Button, "Kind".to_string())));
    assert_eq!(table.offered("Kind"), [STOP]);
}

/// Only a column that says so offers to group by it.
#[test]
fn a_column_that_is_not_groupable_does_not_offer_it() {
    let mut table = Gathered::by(&["kind"]);
    assert_eq!(table.offered("Size"), Vec::<String>::new());
}

/// Rows grouped or ungrouped by the application take the cursor with them, and from a group's row that goes, to a row still there.
#[test]
fn the_cursor_stays_on_a_row_as_the_application_groups_them() {
    let mut table = Gathered::by(&["kind"]);
    table.stage.click(Role::GridCell, "march");
    for groups in [vec!["kind", "year"], vec![], vec!["year"]] {
        table.groups.set(groups);
        table.stage.settle();
        assert_eq!(table.at(), "march");
    }
    table.stage.click(Role::RowHeader, "2001, 4 rows");
    table.stage.key(NamedKey::Enter);
    assert_eq!(table.at(), "2001, 4 rows");
    table.groups.set(vec![]);
    table.stage.settle();
    assert!(table.lines().contains(&table.at()), "{}", table.at());
    assert!(
        table.heard.borrow().is_empty(),
        "the application wrote them"
    );
}

/// A table handed no `groups` keeps its own, and tells what they become.
#[test]
fn a_table_keeps_its_own_groups() {
    let heard = Rc::<RefCell<Vec<Vec<&str>>>>::default();
    let hears = Rc::clone(&heard);
    let mut stage = Stage::new(move || {
        let props = TableProps::props()
            .children(of_files(signal(kept())))
            .on_groups_change(move |groups| hears.borrow_mut().push(groups))
            .label("Files");
        table(props.build()).expect("the table builds")
    });
    stage.secondary_click(Role::ColumnHeader, "Year");
    stage.click(Role::MenuItem, GROUP);
    assert_eq!(*heard.borrow(), [["year"]]);
    assert!(stage.names(Role::Row).contains(&"2001, 4 rows".to_string()));
}

/// A grid whose rows first come to open while a menu stands over it, as rows that arrive late do, is the same control once the menu closes: it takes the keyboard back where its cursor was.
#[test]
fn rows_that_come_to_open_under_a_menu_leave_the_keyboard_its_grid() {
    let mut table = Gathered::by(&[]);
    assert_eq!(table.offered("Kind"), [GROUP]);
    table.groups.set(vec!["year"]);
    table.stage.settle();
    table.stage.key(NamedKey::Escape);
    assert_eq!(table.stage.names(Role::TreeGrid), ["Files"]);
    assert_eq!(table.at(), "Kind");
    table.stage.key(NamedKey::ArrowLeft);
    table.stage.key(NamedKey::ArrowDown);
    assert_eq!(table.at(), "2001, 4 rows");
}
