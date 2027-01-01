use std::cell::RefCell;
use std::collections::HashSet;

use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::testing::scoped;
use telar::{Reactive, RwSignal, signal};

use super::*;
use crate::collections::table::content::{RowContent, TableContent};
use crate::collections::table::groups::grouped;
use crate::{CellProps, TableColumnProps, TableRowProps, cell, table_column, table_row};

type Named = &'static str;

/// The rows of a table and what was read of them, as `row column`, since it was last asked.
struct Watched {
    source: RwSignal<Vec<(Named, [Named; 2])>>,
    sort: RwSignal<Vec<TableSort<Named>>>,
    rows: Memo<Lines<Named, Named>>,
    read: Rc<RefCell<Vec<String>>>,
}

impl Watched {
    fn new(rows: Vec<(Named, [Named; 2])>) -> Self {
        let (source, sort) = (signal(rows), signal(Vec::new()));
        let read: Rc<RefCell<Vec<String>>> = Rc::default();
        let told = Rc::clone(&read);
        let content: TableContent<Named, Named> = markup(move |table| {
            for key in ["name", "size"] {
                let column = TableColumnProps::props().key(key).label(key);
                MarkupCall::call(table, column.build(), table_column)?;
            }
            let told = Rc::clone(&told);
            MarkupEach::each(
                table,
                move || source.get(),
                |(key, _)| *key,
                move |rows, row| {
                    let told = Rc::clone(&told);
                    let cells: RowContent<_, Named> = markup(move |cells| {
                        for (at, column) in ["name", "size"].into_iter().enumerate() {
                            let told = Rc::clone(&told);
                            let said = Reactive::of(move || {
                                let (key, said) = row.get();
                                told.borrow_mut().push(format!("{key} {column}"));
                                said[at].to_string()
                            });
                            let props = CellProps::props().column(column).text(said);
                            MarkupCall::call(cells, props.build(), cell)?;
                        }
                        Ok(())
                    });
                    let row = TableRowProps::props().children(cells);
                    MarkupCall::call(rows, row.build(), table_row)
                },
                0.0,
            )
        });
        let declared = content.declared().expect("the rows are declared");
        Self {
            source,
            sort,
            rows: ordered(declared, move || sort.get()),
            read,
        }
    }

    fn sort_by(&self, column: Named, direction: SortDirection) {
        self.sort.set(vec![TableSort { column, direction }]);
    }

    fn order(&self) -> Vec<Named> {
        self.rows.with(|rows| {
            rows.iter()
                .filter_map(|row| row.row_key().copied())
                .collect()
        })
    }

    fn read(&self) -> Vec<String> {
        self.read.take()
    }
}

fn files() -> Vec<(Named, [Named; 2])> {
    vec![
        ("b", ["beta", "12"]),
        ("a", ["Alpha", "9"]),
        ("g", ["gamma", "100"]),
    ]
}

#[test]
fn rows_in_the_order_they_were_listed_are_not_read_to_be_ordered() {
    let _held = scoped(|| {
        let watched = Watched::new(files());
        assert_eq!(watched.order(), ["b", "a", "g"]);
        assert_eq!(watched.read(), [""; 0]);
    });
}

#[test]
fn only_the_column_the_rows_are_sorted_by_is_read_and_once_for_both_ways() {
    let _held = scoped(|| {
        let watched = Watched::new(files());
        watched.sort_by("size", SortDirection::Ascending);
        assert_eq!(watched.order(), ["a", "b", "g"]);
        assert_eq!(watched.read(), ["b size", "a size", "g size"]);
        watched.sort_by("size", SortDirection::Descending);
        assert_eq!(watched.order(), ["g", "b", "a"]);
        assert_eq!(watched.read(), [""; 0], "sorting again reads no cell");
    });
}

#[test]
fn a_changed_row_is_read_again_and_no_other() {
    let _held = scoped(|| {
        let watched = Watched::new(files());
        watched.sort_by("size", SortDirection::Ascending);
        watched.order();
        watched.read();
        watched.source.update(|rows| rows[0].1[1] = "200");
        assert_eq!(watched.order(), ["a", "g", "b"]);
        assert_eq!(watched.read(), ["b size"]);
        watched
            .source
            .update(|rows| rows.push(("d", ["delta", "50"])));
        assert_eq!(watched.order(), ["a", "d", "g", "b"]);
        assert_eq!(watched.read(), ["d size"]);
        watched.source.update(|rows| {
            rows.remove(0);
        });
        assert_eq!(watched.order(), ["a", "d", "g"]);
        assert_eq!(watched.read(), [""; 0]);
    });
}

#[test]
fn figures_come_before_words_and_words_are_compared_case_aside() {
    let _held = scoped(|| {
        let watched = Watched::new(vec![
            ("1", ["beta", ""]),
            ("2", ["100", ""]),
            ("3", ["Alpha", ""]),
            ("4", ["9", ""]),
        ]);
        watched.sort_by("name", SortDirection::Ascending);
        assert_eq!(watched.order(), ["4", "2", "3", "1"]);
    });
}

#[test]
fn rows_that_sort_the_same_stay_as_they_were_listed_either_way() {
    let _held = scoped(|| {
        let watched = Watched::new(vec![
            ("x", ["same", "1"]),
            ("y", ["same", "2"]),
            ("z", ["other", "3"]),
        ]);
        watched.sort_by("name", SortDirection::Ascending);
        assert_eq!(watched.order(), ["z", "x", "y"]);
        watched.sort_by("name", SortDirection::Descending);
        assert_eq!(watched.order(), ["x", "y", "z"]);
    });
}

/// A cell with nothing in it tells nothing of its row, so it is out of the way of those that do, whichever way they are read.
#[test]
fn what_holds_nothing_comes_last_either_way() {
    let _held = scoped(|| {
        let watched = Watched::new(vec![
            ("blank", ["", ""]),
            ("words", ["b", ""]),
            ("spaces", ["  ", ""]),
            ("figure", ["3", ""]),
        ]);
        watched.sort_by("name", SortDirection::Ascending);
        assert_eq!(watched.order(), ["figure", "words", "blank", "spaces"]);
        watched.sort_by("name", SortDirection::Descending);
        assert_eq!(watched.order(), ["words", "figure", "blank", "spaces"]);
    });
}

#[test]
fn a_number_that_is_none_and_an_option_with_nothing_are_empty() {
    let empty = |value: CellValue| SortValue::from(value) == SortValue::Empty;
    assert!(empty(f64::NAN.into()) && empty(None::<u32>.into()) && empty(None::<String>.into()));
    assert!(!empty(Some(0u32).into()) && !empty("a".into()));
}

/// Words stand where a reader of the language looks for them, and move as it changes.
#[test]
fn words_are_in_the_order_of_the_language_in_force() {
    let _held = scoped(|| {
        telar::set_locale(telar::locale_tag!("en"));
        let watched = Watched::new(vec![
            ("oso", ["oso", ""]),
            ("ñandú", ["ñandú", ""]),
            ("nz", ["nz", ""]),
            ("file 10", ["file 10", ""]),
            ("file 9", ["file 9", ""]),
        ]);
        watched.sort_by("name", SortDirection::Ascending);
        assert_eq!(watched.order(), ["file 9", "file 10", "ñandú", "nz", "oso"]);
        telar::set_locale(telar::locale_tag!("es"));
        assert_eq!(watched.order(), ["file 9", "file 10", "nz", "ñandú", "oso"]);
        telar::set_locale(telar::locale_tag!("en"));
    });
}

/// A folder of `inside`, which tells `declared` of each row written for what is in it, and the rows listed of a table that holds it alone while those of `open` are.
fn folder_of(
    inside: RwSignal<Vec<Named>>,
    open: RwSignal<HashSet<Named>>,
    declared: Rc<RefCell<Vec<Named>>>,
) -> Memo<Lines<Named, Named>> {
    let named = |name: Reactive<String>| CellProps::props().column("name").text(name).build();
    let content: TableContent<Named, Named> = markup(move |table| {
        let column = TableColumnProps::props().key("name").label("name");
        MarkupCall::call(table, column.build(), table_column)?;
        let declared = Rc::clone(&declared);
        let held: RowContent<Named, Named> = markup(move |row| {
            MarkupCall::call(row, named(Reactive::of(|| "folder".to_string())), cell)?;
            let declared = Rc::clone(&declared);
            MarkupEach::each(
                row,
                move || inside.get(),
                |name| *name,
                move |rows, name| {
                    declared.borrow_mut().push(name.peek());
                    let held = markup(move |row| {
                        let name = Reactive::of(move || name.get().to_string());
                        MarkupCall::call(row, named(name), cell)
                    });
                    let row = TableRowProps::props().children(held).build();
                    MarkupCall::call(rows, row, table_row)
                },
                0.0,
            )
        });
        let row = TableRowProps::props().key("folder").children(held);
        MarkupCall::call(table, row.build(), table_row)
    });
    let listed = content.declared().expect("the rows are declared");
    let nests = memo(move || listed.with(|listed| listed.rows.iter().any(|row| row.opens())));
    let rows = ordered(listed, Vec::new);
    expanded(
        listed,
        rows,
        grouped(listed, rows, Vec::new, Vec::new),
        Vec::new,
        nests,
        Opening {
            rows: open.into(),
            collapsed: signal(HashSet::new()).into(),
        },
    )
    .expect("the rows are listed")
}

fn keys_of(rows: Memo<Lines<Named, Named>>) -> Vec<Named> {
    rows.with(|rows| {
        rows.iter()
            .filter_map(|row| row.row_key().copied())
            .collect()
    })
}

/// A shut row costs what one row does however many it holds: the first of them alone is written, to know that it opens.
#[test]
fn the_rows_inside_a_shut_one_are_not_written_until_it_opens() {
    let _held = scoped(|| {
        let (inside, open) = (signal(vec!["a", "b", "c"]), signal(HashSet::new()));
        let declared: Rc<RefCell<Vec<Named>>> = Rc::default();
        let rows = folder_of(inside, open, Rc::clone(&declared));
        assert_eq!(keys_of(rows), ["folder"]);
        assert!(rows.with(|rows| rows[0].opens()));
        inside.update(|inside| inside.push("d"));
        assert_eq!(keys_of(rows), ["folder"]);
        assert_eq!(declared.take(), ["a"]);
        open.set(HashSet::from(["folder"]));
        assert_eq!(keys_of(rows), ["folder", "a", "b", "c", "d"]);
        assert_eq!(declared.take(), ["a", "b", "c", "d"]);
        inside.set(Vec::new());
        assert_eq!(keys_of(rows), ["folder"]);
        assert!(rows.with(|rows| !rows[0].opens()), "it holds no more rows");
    });
}

/// Two rows of one key could not be told apart, whatever each is inside: the table stays as it was.
#[test]
fn a_row_inside_one_of_its_own_key_is_not_listed() {
    let _held = scoped(|| {
        let (inside, open) = (signal(vec!["a", "folder"]), signal(HashSet::new()));
        let rows = folder_of(inside, open, Rc::default());
        assert_eq!(keys_of(rows), ["folder"]);
        open.set(HashSet::from(["folder"]));
        assert_eq!(keys_of(rows), ["folder"]);
        inside.set(vec!["a", "b"]);
        assert_eq!(keys_of(rows), ["folder", "a", "b"]);
    });
}
