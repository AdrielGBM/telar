use telar::focus::Role;
use telar::testing::{Scoped, install_test_face, lay_out, scoped};
use telar::{AccessNode, AnyCommand, ComponentList, KeySequence, relayout_if_dirty, signal};

use crate::shared::shown_chord;
use crate::test_support::{Done, doing};
use crate::{CommandMenuProps, NoKey, command_menu, command_rows};

#[derive(Clone, Copy, Debug, PartialEq, telar::Commands)]
#[commands(name = "file")]
enum File {
    #[command(label = "Save", group = "File", keys("Mod+S"))]
    Save,
    #[command(label = "Zoom in", group = "View")]
    ZoomIn,
    #[command(label = "Print", group = "File")]
    Print,
}

#[derive(Clone, Copy, Debug, PartialEq, telar::Commands)]
#[commands(name = "about")]
enum About {
    #[command(label = "Version")]
    Version,
    #[command(label = "Rulers", group = "View")]
    Rulers,
}

const SAVE: crate::test_support::Does = crate::test_support::Does("file.save", "Mod+S");

/// A command menu of both sets, open over a page that binds only the saving.
fn opened() -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    install_test_face();
    telar::backend::set_surface_size(telar::Size::new(800.0, 600.0));
    let tree = scoped(|| {
        let all = [AnyCommand::all_of::<File>(), AnyCommand::all_of::<About>()];
        let menu = command_menu(
            CommandMenuProps::props()
                .label("Commands")
                .open(signal(true))
                .children(command_rows::<NoKey>(all.concat()))
                .build(),
        )
        .unwrap();
        let page = doing("page", &[SAVE], &Done::default(), vec![menu]);
        lay_out(page.layout_node(), 800.0, 600.0);
        ComponentList::new(page)
    });
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    tree
}

fn save_keys() -> KeySequence {
    KeySequence::parse("Mod+S").unwrap()
}

/// The rows a reader meets, in order.
fn rows(tree: &ComponentList) -> Vec<AccessNode> {
    let mut nodes = telar::inspect::snapshot(&tree.commands());
    nodes.retain(|node| node.role == Role::MenuItem);
    nodes
}

/// Each command stands once under its group, wherever its set lists it, one of a second set beside those of the first.
#[test]
fn the_commands_of_every_set_are_rows_under_their_groups() {
    let names = rows(&opened()).into_iter().map(|row| row.name);
    let names: Vec<String> = names.collect();
    let save = format!("Save {}", shown_chord(&save_keys()));
    assert_eq!(names, [&save, "Print", "Zoom in", "Rulers", "Version"]);
}

#[test]
fn a_row_shows_the_keys_of_its_command_and_is_disabled_while_nothing_binds_it() {
    let tree = opened();
    let row = |label: &str| {
        let mut rows = rows(&tree).into_iter();
        rows.find(|row| row.name.starts_with(label))
            .expect("the menu lists every command")
    };
    let save = save_keys()
        .chord()
        .unwrap()
        .aria(telar::keyboard_convention());
    assert_eq!(
        row("Save").keyboard_shortcut.as_deref(),
        Some(save.as_str())
    );
    assert!(row("Save").enabled && !row("Print").enabled);
}
