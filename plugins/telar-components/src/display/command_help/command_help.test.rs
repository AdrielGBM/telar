use telar::focus::Role;
use telar::testing::{find_text, install_test_face, lay_out, scoped};
use telar::{AnyCommand, ComponentList, KeySequence, keys};

use crate::shared::shown_chord;
use crate::{CommandHelpProps, command_help};

#[derive(Clone, Copy, Debug, PartialEq, telar::Commands)]
#[commands(name = "file")]
enum File {
    #[command(label = "Save", group = "File", keys("Mod+S"))]
    Save,
    #[command(
        label = "Zoom in",
        group = "View",
        keys("Mod+=", "F7"),
        unlisted("Mod+NumAdd")
    )]
    ZoomIn,
    #[command(label = "Export", group = "File")]
    Export,
    #[command(label = "Print", group = "File", keys("Mod+P"))]
    Print,
}

fn heard(keys: KeySequence) -> String {
    shown_chord(&keys)
}

/// Each list a reader meets, by its name, with the shortcuts on its lines.
fn lists(tree: &ComponentList) -> Vec<(String, Vec<String>)> {
    let mut lists: Vec<(String, Vec<String>)> = Vec::new();
    for node in telar::inspect::snapshot(&tree.commands()) {
        match node.role {
            Role::List => lists.push((node.name, Vec::new())),
            Role::KeyboardInput => {
                let (_, shortcuts) = lists.last_mut().expect("a shortcut stands in a list");
                shortcuts.push(node.name);
            }
            _ => {}
        }
    }
    lists
}

#[test]
fn the_shortcuts_of_a_set_are_listed_under_their_groups_and_a_command_with_none_is_left_out() {
    crate::test_support::fresh_layout_runtime();
    install_test_face();
    let tree = scoped(|| {
        let help = command_help(
            CommandHelpProps::props()
                .commands(AnyCommand::all_of::<File>())
                .build(),
        )
        .unwrap();
        lay_out(help.layout_node(), 300.0, 400.0);
        ComponentList::new(help)
    });
    assert_eq!(
        lists(&tree),
        [
            (
                "File".to_string(),
                vec![heard(keys!("Mod+S")), heard(keys!("Mod+P"))]
            ),
            (
                "View".to_string(),
                vec![heard(keys!("Mod+=")), heard(keys!("F7"))]
            ),
        ]
    );
    assert!(find_text(&tree, "Zoom in"));
    assert!(!find_text(&tree, "Export"));
}
