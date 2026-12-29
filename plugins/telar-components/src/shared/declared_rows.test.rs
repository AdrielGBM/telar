use std::cell::Cell;

use telar::__markup::markup;
use telar::{Container, ControlSize, LayoutScrollArea, LayoutStyle, RwSignal, signal};

use super::*;
use crate::shared::collection::CollectionState;
use crate::shared::rows::RowPlaces;
use crate::shared::selection::{RowSelection, Selection};
use crate::{SeparatorProps, item, separator};

type Key = &'static str;

fn empty_row<P>(_: P) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
}

fn plain(sink: &mut RowsSink<Key>, label: &'static str) -> Result<(), LayoutError> {
    MarkupCall::call(sink, ItemProps::props().label(label).build(), item)
}

fn item_of(sink: &mut RowsSink<Key>, label: ReadSignal<&'static str>) -> Result<(), LayoutError> {
    MarkupCall::call(
        sink,
        ItemProps::props()
            .label(Reactive::of(move || label.get().to_string()))
            .build(),
        item,
    )
}

fn keyed(sink: &mut RowsSink<Key>, key: Key, label: &'static str) -> Result<(), LayoutError> {
    MarkupCall::call(sink, ItemProps::props().key(key).label(label).build(), item)
}

fn rule(sink: &mut RowsSink<Key>) -> Result<(), LayoutError> {
    MarkupCall::call(sink, SeparatorProps::props().build(), separator)
}

fn group(
    sink: &mut RowsSink<Key>,
    label: &'static str,
    rows: Rows<Key>,
) -> Result<(), LayoutError> {
    let props = GroupProps::props().label(label).children(rows).build();
    MarkupCall::call(sink, props, crate::group)
}

fn submenu(
    sink: &mut RowsSink<Key>,
    label: &'static str,
    rows: Rows<Key>,
) -> Result<(), LayoutError> {
    let props = SubmenuProps::props().label(label).children(rows).build();
    MarkupCall::call(sink, props, crate::submenu)
}

fn at(path: &[usize]) -> RowId<Key> {
    RowId::At(path.to_vec())
}

/// Each row as its host lists it: its label, id, kind, depth, submenu and group.
type Shape = (
    String,
    RowId<Key>,
    RowKind,
    usize,
    Option<RowId<Key>>,
    Option<RowId<Key>>,
);

fn shape(rows: &RowCollection<Key>) -> Vec<Shape> {
    rows.iter()
        .map(|row| {
            (
                row.text.clone(),
                row.id.clone(),
                row.kind,
                row.depth,
                row.parent.clone(),
                row.group.clone(),
            )
        })
        .collect()
}

fn listed(rows: &Rows<Key>, mode: Mode) -> RowCollection<Key> {
    rows.flatten(mode).expect("the rows are declared")
}

fn refusal(rows: &Rows<Key>, mode: Mode) -> String {
    match rows.flatten(mode) {
        Ok(_) => panic!("the rows were listed, though they break a rule of their host"),
        Err(error) => error.to_string(),
    }
}

fn index_of(rows: &RowCollection<Key>, text: &str) -> usize {
    rows.iter()
        .position(|row| row.text == text)
        .unwrap_or_else(|| panic!("no row says {text:?}"))
}

/// A menu's rows: a keyed row, a rule, a group holding a loop, and a submenu of rows given no key.
fn menu_rows() -> Rows<Key> {
    markup(|rows| {
        keyed(rows, "new", "New")?;
        rule(rows)?;
        group(
            rows,
            "Recent",
            markup(|rows| {
                MarkupEach::each(rows, || vec!["a.md", "b.md"], |name| *name, item_of, 0.0)
            }),
        )?;
        submenu(
            rows,
            "Theme",
            markup(|rows| {
                plain(rows, "Light")?;
                plain(rows, "Dark")
            }),
        )
    })
}

#[test]
fn literal_rows_a_loop_a_group_and_a_submenu_flatten_in_order_with_where_each_stands() {
    let rows = listed(&menu_rows(), Mode::Activating);
    let keyed = |key| RowId::Keyed(key);
    let expected: Vec<Shape> = vec![
        ("New".into(), keyed("new"), RowKind::Item, 0, None, None),
        (String::new(), at(&[1]), RowKind::Rule, 0, None, None),
        ("Recent".into(), at(&[2]), RowKind::Heading, 0, None, None),
        (
            "a.md".into(),
            keyed("a.md"),
            RowKind::Item,
            0,
            None,
            Some(at(&[2])),
        ),
        (
            "b.md".into(),
            keyed("b.md"),
            RowKind::Item,
            0,
            None,
            Some(at(&[2])),
        ),
        ("Theme".into(), at(&[3]), RowKind::Branch, 0, None, None),
        (
            "Light".into(),
            at(&[3, 0]),
            RowKind::Item,
            1,
            Some(at(&[3])),
            None,
        ),
        (
            "Dark".into(),
            at(&[3, 1]),
            RowKind::Item,
            1,
            Some(at(&[3])),
            None,
        ),
    ];
    assert_eq!(shape(&rows), expected);
}

#[test]
fn an_option_is_keyed_by_its_value() {
    let rows: Rows<Key> = markup(|rows| {
        MarkupCall::call(
            rows,
            crate::OptionProps::props()
                .value("png")
                .label("PNG")
                .build(),
            crate::option,
        )
    });
    let rows = listed(&rows, Mode::Choosing);
    assert_eq!(rows[0].id, RowId::Keyed("png"));
    assert_eq!(rows[0].text, "PNG");
}

#[test]
fn declaring_rows_builds_none_of_them_until_the_host_builds_one() {
    let builds = Rc::new(Cell::new(0));
    let counted = Rc::clone(&builds);
    let rows: Rows<Key> = markup(move |rows| {
        let counted = Rc::clone(&counted);
        MarkupCall::call(
            rows,
            ItemProps::props().key("only").label("Only").build(),
            move |props| {
                counted.set(counted.get() + 1);
                empty_row(props)
            },
        )
    });
    let listed = listed(&rows, Mode::Choosing);
    assert_eq!(builds.get(), 0, "listing a row built it");
    listed[0]
        .build()
        .expect("the row builds from its declaration");
    listed[0]
        .build()
        .expect("the row builds again once shown again");
    assert_eq!(builds.get(), 2);
}

#[test]
fn an_item_given_no_key_is_refused_in_a_host_that_chooses_rows() {
    let rows: Rows<Key> = markup(|rows| {
        keyed(rows, "apple", "Apple")?;
        plain(rows, "Pear")
    });
    assert!(refusal(&rows, Mode::Choosing).contains("\"Pear\" of a list or a select has no key"));
    assert_eq!(listed(&rows, Mode::Activating).len(), 2);

    let looped: Rows<Key> =
        markup(|rows| MarkupEach::each(rows, || vec!["fig"], |name| *name, item_of, 0.0));
    assert_eq!(listed(&looped, Mode::Choosing)[0].id, RowId::Keyed("fig"));
}

#[test]
fn a_submenu_is_refused_in_a_host_that_chooses_rows() {
    assert!(refusal(&menu_rows(), Mode::Choosing).contains("the `submenu` \"Theme\""));
}

#[test]
fn a_link_or_an_action_on_an_item_is_refused_anywhere_but_in_a_list() {
    let linked: Rows<Key> = markup(|rows| {
        let props = ItemProps::props()
            .key("guide")
            .label("Guide")
            .to(telar::Location::root().segment("guide"))
            .build();
        MarkupCall::call(rows, props, item)
    });
    let acted: Rows<Key> = markup(|rows| {
        let props = ItemProps::props()
            .key("logo")
            .label("Logo")
            .action(telar::Children::new(|| Ok(Vec::new())))
            .build();
        MarkupCall::call(rows, props, item)
    });
    assert_eq!(listed(&linked, Mode::Choosing).len(), 1);
    assert_eq!(listed(&acted, Mode::Choosing).len(), 1);
    for mode in [Mode::Picking, Mode::Activating] {
        assert!(refusal(&linked, mode).contains("\"Guide\" takes `to:`"));
        assert!(refusal(&acted, mode).contains("\"Logo\" takes `action:`"));
    }
}

#[test]
fn a_submenu_or_an_item_given_no_key_is_refused_where_a_dropped_list_picks_rows() {
    assert!(refusal(&menu_rows(), Mode::Picking).contains("the `submenu` \"Theme\""));
    let rows: Rows<Key> = markup(|rows| plain(rows, "Pear"));
    assert!(refusal(&rows, Mode::Picking).contains("\"Pear\" of a list or a select has no key"));
}
#[test]
fn a_branch_holds_rows_keyed_by_their_own_key_and_rules_by_their_place() {
    let shown = signal(true);
    let rows: Rows<Key> = markup(move |rows| {
        MarkupFlow::branch(
            rows,
            move || (shown.get(), ()),
            move |rows, _| match shown.get() {
                true => {
                    MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
                    MarkupCall::call(
                        rows,
                        ItemProps::props().key("undo").label("Undo").build(),
                        item,
                    )
                }
                false => Ok(()),
            },
        )
    });
    assert_eq!(
        shape(&listed(&rows, Mode::Activating))
            .into_iter()
            .map(|(text, id, ..)| (text, id))
            .collect::<Vec<_>>(),
        vec![
            (String::new(), at(&[0, 0])),
            ("Undo".into(), RowId::Keyed("undo"))
        ],
    );
}

/// A submenu is named as an item is: by its own `key:` under a branch, and by the key of the loop it is written in, so the rows it opens stand under that name wherever the rows before it go.
#[test]
fn a_submenu_is_named_by_its_own_key_under_a_branch_and_by_a_loops_key_in_one() {
    let shown = signal(true);
    let rows: Rows<Key> = markup(move |rows| {
        MarkupFlow::branch(
            rows,
            move || (shown.get(), ()),
            move |rows, _| match shown.get() {
                true => {
                    let props = SubmenuProps::props()
                        .key("share")
                        .label("Share")
                        .children(markup(|rows| keyed(rows, "mail", "Mail")))
                        .build();
                    MarkupCall::call(rows, props, crate::submenu)
                }
                false => Ok(()),
            },
        )?;
        MarkupEach::each(
            rows,
            || vec!["recent"],
            |name| *name,
            |rows, _| submenu(rows, "Recent", markup(|rows| keyed(rows, "a", "a.md"))),
            0.0,
        )
    });
    let named: Vec<_> = shape(&listed(&rows, Mode::Activating))
        .into_iter()
        .map(|(text, id, _, _, parent, _)| (text, id, parent))
        .collect();
    assert_eq!(
        named,
        vec![
            ("Share".into(), RowId::Keyed("share"), None),
            (
                "Mail".into(),
                RowId::Keyed("mail"),
                Some(RowId::Keyed("share"))
            ),
            ("Recent".into(), RowId::Keyed("recent"), None),
            (
                "a.md".into(),
                RowId::Keyed("a"),
                Some(RowId::Keyed("recent"))
            ),
        ],
    );
}

/// A group's rows are declared apart from the branch holding the group, so the branch cannot refuse one given no key as it is written; it is refused as it is listed.
#[test]
fn a_groups_row_given_no_key_under_a_branch_is_refused() {
    let rows: Rows<Key> = markup(|rows| {
        MarkupFlow::branch(
            rows,
            || ((), ()),
            |rows, _| {
                let props = GroupProps::props()
                    .label("Edit")
                    .children(markup(|rows| plain(rows, "Undo")))
                    .build();
                MarkupCall::call(rows, props, crate::group)
            },
        )
    });
    assert!(refusal(&rows, Mode::Activating).contains("\"Undo\" stands under an `if`"));
}

#[test]
fn a_loop_without_a_key_names_its_rows_by_place_unless_what_it_reads_can_move_them() {
    let labels = signal(vec!["Small", "Large"]);
    let reading: Rows<Key> = markup(move |rows| {
        MarkupFlow::repeat(
            rows,
            move || labels.get(),
            move |rows| {
                for label in labels.get() {
                    plain(rows, label)?;
                }
                Ok(())
            },
        )
    });
    assert!(refusal(&reading, Mode::Activating).contains("\"Small\" stands under an `if`"));

    let fixed: Rows<Key> = markup(|rows| {
        MarkupFlow::repeat(
            rows,
            || (),
            |rows| {
                for label in ["Small", "Large"] {
                    plain(rows, label)?;
                }
                Ok(())
            },
        )
    });
    assert_eq!(
        shape(&listed(&fixed, Mode::Activating))
            .into_iter()
            .map(|(text, id, ..)| (text, id))
            .collect::<Vec<_>>(),
        vec![("Small".into(), at(&[0, 0])), ("Large".into(), at(&[0, 1]))],
    );
}

/// A loop inside a branch names its rows by its `key` as it does anywhere, though the branch's own rows need keys of their own.
#[test]
fn a_loop_inside_a_branch_names_its_rows_by_its_key() {
    let rows: Rows<Key> = markup(|rows| {
        MarkupFlow::branch(
            rows,
            || ((), ()),
            |rows, _| MarkupEach::each(rows, || vec!["fig"], |name| *name, item_of, 0.0),
        )
    });
    assert_eq!(listed(&rows, Mode::Choosing)[0].id, RowId::Keyed("fig"));
}

/// What a row its host draws makes builds nothing, and a rule is built as it is written.
#[test]
fn only_a_row_built_as_it_is_written_builds_anything() {
    crate::test_support::fresh_layout_runtime();
    let rows: Rows<Key> = markup(|rows| {
        rule(rows)?;
        keyed(rows, "undo", "Undo")
    });
    let listed = listed(&rows, Mode::Activating);
    assert_eq!(listed[0].build().expect("a rule builds").len(), 1);
    assert!(
        listed[1]
            .build()
            .expect("a drawn row builds nothing")
            .is_empty()
    );
}

#[test]
fn a_loop_names_the_first_row_its_body_declares_and_refuses_a_second_given_no_key() {
    let rows: Rows<Key> = markup(|rows| {
        MarkupEach::each(
            rows,
            || vec!["a"],
            |name| *name,
            |rows, name| {
                rule(rows)?;
                item_of(rows, name)?;
                plain(rows, "Again")
            },
            0.0,
        )
    });
    assert!(
        refusal(&rows, Mode::Activating)
            .contains("\"Again\" stands under an `if`, a `match` or a loop")
    );
}

#[test]
fn two_rows_sharing_a_key_are_refused() {
    let rows: Rows<Key> = markup(|rows| {
        keyed(rows, "same", "First")?;
        keyed(rows, "same", "Second")
    });
    assert!(refusal(&rows, Mode::Choosing).contains("\"First\" and \"Second\" share one key"));
}

#[test]
fn the_listed_rows_follow_what_their_markup_reads_and_stay_while_it_breaks_a_rule() {
    let names: RwSignal<Vec<Key>> = signal(vec!["a", "b"]);
    let rows: Rows<Key> =
        markup(move |rows| MarkupEach::each(rows, move || names.get(), |name| *name, item_of, 0.0));
    let declared = rows.declared(Mode::Choosing).expect("the rows are listed");
    let texts =
        || declared.with(|rows| rows.iter().map(|row| row.text.clone()).collect::<Vec<_>>());
    assert_eq!(texts(), ["a", "b"]);
    names.set(vec!["c"]);
    assert_eq!(texts(), ["c"]);
    names.set(vec!["d", "d"]);
    assert_eq!(texts(), ["c"], "two rows sharing a key are not listed");
    names.set(vec!["d", "e"]);
    assert_eq!(texts(), ["d", "e"]);
}

#[test]
fn rows_that_break_a_rule_from_the_start_are_refused_to_whoever_builds_their_host() {
    let rows: Rows<Key> =
        markup(|rows| MarkupEach::each(rows, || vec!["c", "c"], |name| *name, item_of, 0.0));
    let refused = rows.declared(Mode::Choosing).err();
    assert_eq!(
        refused.expect("two rows share a key").to_string(),
        "layout error: the rows \"c\" and \"c\" share one key, which names one row: give each its own"
    );
}

#[test]
fn set_position_and_size_count_the_rows_of_one_submenu_and_group_skipping_headings_and_rules() {
    let rows: Rows<Key> = markup(|rows| {
        plain(rows, "Cut")?;
        rule(rows)?;
        plain(rows, "Copy")?;
        group(
            rows,
            "Paste",
            markup(|rows| {
                plain(rows, "Paste plain")?;
                rule(rows)?;
                plain(rows, "Paste styled")
            }),
        )?;
        submenu(rows, "More", markup(|rows| plain(rows, "Select all")))
    });
    let rows = listed(&rows, Mode::Activating);
    let shown = rows.shown_for(None);
    let place = |text| shown[index_of(&rows, text)].position;
    assert_eq!(place("Cut"), Some((1, 3)));
    assert_eq!(place("Copy"), Some((2, 3)));
    assert_eq!(place("More"), Some((3, 3)));
    assert_eq!(place("Paste plain"), Some((1, 2)));
    assert_eq!(place("Paste styled"), Some((2, 2)));
    assert_eq!(place("Select all"), Some((1, 1)));
    assert_eq!(place("Paste"), None);
}

#[test]
fn a_rule_shows_only_between_shown_rows_and_once_where_rules_meet() {
    let rows: Rows<Key> = markup(|rows| {
        rule(rows)?;
        plain(rows, "Open")?;
        rule(rows)?;
        rule(rows)?;
        plain(rows, "Save")?;
        rule(rows)
    });
    let rows = listed(&rows, Mode::Activating);
    let rules = |rows: &RowCollection<Key>| {
        (0..rows.len())
            .filter(|&at| rows[at].kind == RowKind::Rule)
            .map(|at| rows.is_rule_shown(at))
            .collect::<Vec<_>>()
    };
    assert_eq!(rules(&rows), [false, false, true, false]);
    let without_save = rows.view(|row| row.text != "Save");
    assert_eq!(rules(&without_save), [false, false, false, false]);
}

/// A menu searched by typing: a row found by a keyword, rows in a submenu, and a group.
fn searched_rows() -> RowCollection<Key> {
    let rows: Rows<Key> = markup(|rows| {
        MarkupCall::call(
            rows,
            ItemProps::props()
                .label("New file")
                .keywords(vec!["create".to_string()])
                .build(),
            item,
        )?;
        submenu(
            rows,
            "Open recent",
            markup(|rows| {
                plain(rows, "report.md")?;
                submenu(rows, "Older", markup(|rows| plain(rows, "draft report.md")))
            }),
        )?;
        group(rows, "File", markup(|rows| plain(rows, "Save")))
    });
    listed(&rows, Mode::Activating)
}

fn found(rows: &RowCollection<Key>, query: &str) -> Vec<(String, Vec<String>)> {
    rows.search(query)
        .into_iter()
        .map(|found| (rows[found.index].text.clone(), found.path))
        .collect()
}

#[test]
fn search_finds_rows_inside_submenus_with_their_path() {
    let rows = searched_rows();
    assert_eq!(
        found(&rows, "report"),
        [
            ("report.md".to_string(), vec!["Open recent".to_string()]),
            (
                "draft report.md".to_string(),
                vec!["Open recent".to_string(), "Older".to_string()]
            ),
        ]
    );
}

#[test]
fn search_finds_a_submenu_by_its_own_label() {
    let rows = searched_rows();
    assert_eq!(
        found(&rows, "recent"),
        [("Open recent".to_string(), Vec::new())]
    );
    let matched = &rows.search("recent")[0];
    let marked: Vec<&str> = matched
        .ranges
        .iter()
        .map(|range| &rows[matched.index].text[range.clone()])
        .collect();
    assert_eq!(marked, ["recent"]);
}

#[test]
fn search_finds_a_row_by_a_keyword_and_by_the_heading_of_its_group() {
    let rows = searched_rows();
    let quietly = |query| {
        rows.search(query)
            .into_iter()
            .map(|found| (rows[found.index].text.clone(), found.ranges.is_empty()))
            .collect::<Vec<_>>()
    };
    assert_eq!(quietly("create"), [("New file".to_string(), true)]);
    assert_eq!(
        quietly("file"),
        [("New file".to_string(), false), ("Save".to_string(), true)]
    );
}

#[test]
fn a_search_shows_the_rows_it_finds_at_any_depth_under_the_headings_of_their_groups() {
    let rows: Rows<Key> = markup(|rows| {
        plain(rows, "Export")?;
        rule(rows)?;
        group(rows, "File", markup(|rows| plain(rows, "Export as")))?;
        rule(rows)?;
        submenu(rows, "Share", markup(|rows| plain(rows, "Export link")))
    });
    let rows = listed(&rows, Mode::Activating);
    let shown = |query| {
        let view = rows.found_view(&rows.search(query));
        view.iter()
            .map(|row| (row.kind, row.text.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        shown("export"),
        [
            (RowKind::Item, "Export".to_string()),
            (RowKind::Rule, String::new()),
            (RowKind::Heading, "File".to_string()),
            (RowKind::Item, "Export as".to_string()),
            (RowKind::Rule, String::new()),
            (RowKind::Item, "Export link".to_string()),
        ]
    );
    assert_eq!(
        shown("share"),
        [
            (RowKind::Rule, String::new()),
            (RowKind::Rule, String::new()),
            (RowKind::Branch, "Share".to_string()),
        ],
        "a branch is found by its own label, and a group holding nothing found shows no heading"
    );
}

#[test]
fn a_panel_shows_the_rows_of_its_submenu() {
    let rows = searched_rows();
    let recent = rows[index_of(&rows, "Open recent")].id.clone();
    let texts =
        |rows: RowCollection<Key>| rows.iter().map(|row| row.text.clone()).collect::<Vec<_>>();
    assert_eq!(
        texts(rows.children_of(Some(&recent))),
        ["report.md", "Older"]
    );
    assert_eq!(
        texts(rows.children_of(None)),
        ["New file", "Open recent", "File", "Save"]
    );
}

fn places() -> RowPlaces {
    let mut made = None;
    LayoutScrollArea::new_with(LayoutStyle::new(), |viewport| {
        let size = ControlSize::default();
        made = Some(RowPlaces::fixed(
            signal(Some(viewport)),
            size,
            crate::shared::row_height(size),
        ));
        Ok(box_item(Container::new(LayoutStyle::column(), vec![])?))
    })
    .expect("an empty scroll area builds");
    made.expect("a scroll area builds its content before it returns")
}

fn menu_state(rows: RowCollection<Key>) -> CollectionState<Rc<Row<Key>>> {
    CollectionState::new(
        move || rows.clone(),
        RowSelection::new(Selection::own()),
        |_| true,
        places(),
        None,
    )
}

#[test]
fn the_open_path_is_the_branch_each_panel_opened_and_shuts_back_onto_it() {
    let rows = searched_rows();
    let id = |text| rows[index_of(&rows, text)].id.clone();
    let state = menu_state(rows.clone());

    state.open_branch(0, &id("Open recent"));
    state.open_branch(1, &id("Older"));
    assert_eq!(state.open_path(), [id("Open recent"), id("Older")]);

    state.open_branch(0, &id("Open recent"));
    assert_eq!(
        state.open_path(),
        [id("Open recent"), id("Older")],
        "the branch open from a panel stays open with what it opened"
    );

    assert_eq!(state.close_branch(), Some(id("Older")));
    assert_eq!(state.open_path(), [id("Open recent")]);
    assert_eq!(state.cursor(), Some(id("Older")));

    state.open_branch(1, &id("report.md"));
    assert_eq!(
        state.open_path(),
        [id("Open recent")],
        "a row that is no branch opens nothing, and shuts nothing above it"
    );

    state.open_branch(0, &id("Save"));
    assert_eq!(
        state.open_path(),
        [],
        "a row of the top panel shuts what that panel opened"
    );

    state.open_branch(0, &id("Open recent"));
    state.close_all();
    assert_eq!(state.open_path(), []);
    assert_eq!(state.close_branch(), None);
}

#[test]
fn what_a_searched_state_finds_follows_its_query() {
    let rows = searched_rows();
    let query = signal(String::from("report"));
    let state = menu_state(rows.clone()).searched(query, |rows, query| rows.search(query));
    let texts = || {
        state
            .found()
            .expect("the state is searched")
            .into_iter()
            .map(|found| rows[found.index].text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(), ["report.md", "draft report.md"]);
    query.set(String::from("save"));
    assert_eq!(texts(), ["Save"]);
    state
        .query()
        .expect("the state is searched")
        .set(String::from("new"));
    assert_eq!(texts(), ["New file"]);
}
