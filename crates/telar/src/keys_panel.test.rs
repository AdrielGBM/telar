use std::cell::RefCell;
use std::rc::Rc;

use layout_core::LayoutStyle;
use platform_core::{Key, ModifiersState};
use reactive_core::signal;
use renderer_core::{Color, RectStyle, TextStyle};
use ui_core::{
    CommandTable, Input, LayoutItem, Lines, StyledContainer, box_item, commands, focus,
    set_page_title,
};
use ui_tree::{ComponentList, PanelAsk, PanelBlock, PanelControl, PanelReport, PanelRow};

use super::*;
use crate::Commands;
use crate::panels::registry::{PanelRead, read_panels};
use crate::testing::{Scoped, install_test_face, key_with, mount, route};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Commands)]
#[commands(name = "editor")]
enum Edit {
    #[command(label = "Save", keys("Mod+S"))]
    Save,
    #[command(label = "Publish", keys("F9"))]
    Publish,
    #[command(label = "Count words")]
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Commands)]
#[commands(name = "copies")]
enum Copies {
    #[command(label = "Save a copy", keys("Mod+S"))]
    Save,
}

type Ran = Rc<RefCell<Vec<Edit>>>;

/// An editor with a field in it, and the commands it ran.
fn editor() -> (Scoped<ComponentList>, focus::FocusId, Ran) {
    install_test_face();
    watch();
    let ran = Ran::default();
    let heard = Rc::clone(&ran);
    let mut field_id = None;
    let tree = mount(
        || {
            let field = Input::new(
                signal(String::new()),
                Lines::One,
                LayoutStyle::new().width(100.0).height(20.0),
                || TextStyle::new(14.0, Color::BLACK),
            )
            .unwrap();
            field_id = Some(field.focus_id());
            StyledContainer::new(
                LayoutStyle::new().flex_column().width(200.0).height(100.0),
                |_| RectStyle::default(),
                vec![box_item(field) as Box<dyn LayoutItem>],
            )
            .unwrap()
            .commands([
                CommandTable::from(
                    commands(CommandScope::Surface, move |edit: Edit| {
                        heard.borrow_mut().push(edit);
                    })
                    .enabled(|edit| edit != Edit::Publish),
                ),
                CommandTable::from(commands(CommandScope::Surface, |_: Copies| {})),
            ])
        },
        200,
        100,
    );
    (tree, field_id.expect("the build ran"), ran)
}

fn ctrl(key: char) -> platform_core::Event {
    let held = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    key_with(Key::Char(key), held)
}

fn read() -> (PanelReport, PanelRead) {
    let panels = read_panels(&PanelAsk::default()).answer.panels;
    assert_eq!(panels.len(), 1);
    let mut read = read_panels(&PanelAsk {
        shown: Some(panels[0].key),
        open_row: None,
    });
    let report = read.answer.shown.take().expect("it is registered");
    (report, read)
}

fn shown(cell: &PanelCell) -> String {
    match cell {
        PanelCell::Text(text) => text.shown.clone(),
        PanelCell::State(name, _) => name.clone(),
        other => panic!("a shortcut is told in words: {other:?}"),
    }
}

/// The rows of every table, in the order the panel has them: the commands, then the conflicts.
fn tables(report: &PanelReport) -> Vec<Vec<PanelRow>> {
    let tables = report.blocks.iter().filter_map(|block| match block {
        PanelBlock::Table(table) => Some(table.rows.clone()),
        _ => None,
    });
    tables.collect()
}

fn words(rows: &[PanelRow]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.cells.iter().map(shown).collect())
        .collect()
}

fn held_now() -> String {
    let (report, _) = read();
    let facts = report.blocks.iter().find_map(|block| match block {
        PanelBlock::Facts(facts) => Some(facts.clone()),
        _ => None,
    });
    let facts = facts.expect("the keys held are always told");
    assert_eq!(facts[0].label, "Keys held");
    shown(&facts[0].value)
}

/// What the history says, the newest last, with the row it is about.
fn history() -> Vec<(String, String, Option<String>)> {
    let entries = read().0.history.entries;
    let told = entries.into_iter().map(|entry| {
        (
            entry.what,
            entry.with.expect("every press ended somehow"),
            entry.about,
        )
    });
    told.collect()
}

#[test]
fn a_surface_has_a_panel_of_its_live_commands_once_one_is_bound() {
    assert!(read_panels(&PanelAsk::default()).answer.panels.is_empty());
    let (_tree, ..) = editor();
    set_page_title(Some("Notes".into()));
    let listed = read_panels(&PanelAsk::default()).answer.panels;
    assert_eq!(listed[0].title, "Shortcuts (Notes)");
    let tables = tables(&read().0);
    assert_eq!(
        words(&tables[0]),
        [
            ["Save", "Ctrl+S", "surface", "box", "enabled"],
            ["Publish", "F9", "surface", "box", "disabled"],
            ["Count words", "none", "surface", "box", "enabled"],
            ["Save a copy", "Ctrl+S", "surface", "box", "enabled"],
        ]
    );
    let conflicts = words(&tables[1]);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0][0], "Ctrl+S");
}

#[test]
fn a_command_runs_from_its_row_and_one_that_cannot_run_has_no_button_to_press() {
    let (_tree, _, ran) = editor();
    let (report, read) = read();
    let rows = tables(&report).swap_remove(0);
    let button = |row: usize| match &rows[row].controls[..] {
        [
            PanelControl::Button {
                action,
                label,
                disabled,
                ..
            },
        ] if label == "Run" => (*action, *disabled),
        other => panic!("a command has one button: {other:?}"),
    };
    assert!(button(1).1);
    let (count, is_disabled) = button(2);
    assert!(!is_disabled);
    assert!(read.actions.run(count));
    assert_eq!(*ran.borrow(), [Edit::Count]);
}

#[test]
fn a_press_is_told_with_the_row_of_the_command_it_ran() {
    let (mut tree, _, ran) = editor();
    route(&mut tree, &ctrl('s'));
    assert_eq!(*ran.borrow(), [Edit::Save]);
    assert_eq!(held_now(), "Ctrl, S");
    let rows = tables(&read().0).swap_remove(0);
    let told = history();
    assert_eq!(told.len(), 1);
    assert_eq!(
        (told[0].0.as_str(), &told[0].2),
        ("Ctrl+S", &Some(rows[0].key.clone()))
    );
    assert!(told[0].1.starts_with("ran "));
}

/// The devtools may be on a screen that is shared, and a field may hold a password.
#[test]
fn what_is_typed_in_a_field_is_told_of_without_saying_what_it_was() {
    let (mut tree, field, _) = editor();
    focus::request(field);
    for letter in "qz".chars() {
        route(
            &mut tree,
            &key_with(Key::Char(letter), ModifiersState::default()),
        );
    }
    assert_eq!(held_now(), "2 typed as text");
    let told = history();
    assert_eq!(
        told,
        vec![("A key".to_owned(), "typed as text".to_owned(), None); 2]
    );
    let (report, _) = read();
    let said = format!("{:?}", report.blocks) + &format!("{told:?}");
    assert!(!said.contains(['q', 'z', 'Q', 'Z']), "{said}");
}

/// A field answers the keys that edit it before any table, which would otherwise look like commands no key runs.
#[test]
fn the_commands_of_the_focused_field_are_listed_first_as_read_by_it() {
    let (_tree, field, _) = editor();
    focus::request(field);
    let rows = words(&tables(&read().0)[0]);
    let copy = rows.iter().find(|row| row[1] == "Ctrl+C");
    let copy = copy.expect("a field can be copied from");
    assert_eq!(copy[2..4], ["read by its box", "textbox"]);
    assert!(rows.len() > 4 && rows[0][2] == "read by its box");
    assert_eq!(
        tables(&read().0)[1].len(),
        1,
        "they are in conflict with nothing"
    );
}
