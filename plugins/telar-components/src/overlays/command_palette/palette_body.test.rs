use telar::{Chord, Key};

use super::{Entry, rank};
use crate::Command;

fn catalog() -> Vec<Command> {
    vec![
        Command::new("open", "Open file")
            .in_group("File")
            .with_shortcut(Chord::new(Key::Char('o')).with_primary()),
        Command::new("save", "Save")
            .in_group("File")
            .with_shortcut(Chord::new(Key::Char('s')).with_primary()),
        Command::new("theme", "Toggle dark mode")
            .in_group("View")
            .with_keywords(["theme", "appearance"]),
        Command::new("zoom", "Zoom in")
            .in_group("View")
            .disabled(true),
        Command::new("about", "About"),
    ]
}

fn labels(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Heading(group) => format!("# {group}"),
            Entry::Item { command, .. } => command.label.to_string(),
        })
        .collect()
}

#[test]
fn with_nothing_typed_every_command_shows_in_its_group_in_order() {
    assert_eq!(
        labels(&rank(&catalog(), "")),
        [
            "# File",
            "Open file",
            "Save",
            "# View",
            "Toggle dark mode",
            "Zoom in",
            "About"
        ]
    );
}

#[test]
fn typing_keeps_the_matches_best_first_and_leads_with_the_best_group() {
    assert_eq!(
        labels(&rank(&catalog(), "save")),
        ["# File", "Save"],
        "only what matches is listed"
    );
    assert_eq!(
        labels(&rank(&catalog(), "o")),
        [
            "# File",
            "Open file",
            "# View",
            "Toggle dark mode",
            "Zoom in",
            "About"
        ],
        "a group is led by its best match, and the groups by theirs"
    );
    assert_eq!(labels(&rank(&catalog(), "zin"))[1], "Zoom in");
}

#[test]
fn a_keyword_or_the_group_finds_a_command_its_name_does_not_spell() {
    assert_eq!(
        labels(&rank(&catalog(), "appearance")),
        ["# View", "Toggle dark mode"]
    );
    assert_eq!(labels(&rank(&catalog(), "file save")), ["# File", "Save"]);
}

#[test]
fn the_matched_characters_of_the_name_are_marked() {
    let ranked = rank(&catalog(), "opf");
    let Entry::Item { command, marks } = &ranked[1] else {
        panic!("a command follows its heading");
    };
    assert_eq!(&*command.id, "open");
    assert_eq!(marks, &[0..2, 5..6]);
}
