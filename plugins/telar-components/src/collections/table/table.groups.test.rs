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
            MarkupCall::call(table, column.sortable(true).build(), table_column)?;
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
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            let props = TableProps::props()
                .children(of_files(files))
                .groups(groups)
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
