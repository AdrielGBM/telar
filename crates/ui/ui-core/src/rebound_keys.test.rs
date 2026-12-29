use std::borrow::Cow;

use platform_core::KeySequence;
use reactive_core::{memo, untrack};

use super::*;
use crate::{CommandSet, DeclaredCommand};

#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Save,
    Find,
    GoToLine,
}

impl DeclaredCommand for Edit {
    fn name(&self) -> Cow<'static, str> {
        match self {
            Self::Save => "edit.save",
            Self::Find => "edit.find",
            Self::GoToLine => "edit.go_to_line",
        }
        .into()
    }

    fn label(&self) -> String {
        self.name().into_owned()
    }

    fn keys(&self) -> Vec<KeySequence> {
        match self {
            Self::Save => vec![keys("Mod+S")],
            Self::Find => vec![keys("Mod+F"), keys("/")],
            Self::GoToLine => vec![keys("G L")],
        }
    }
}

impl CommandSet for Edit {
    fn all() -> Vec<Self> {
        vec![Self::Save, Self::Find, Self::GoToLine]
    }
}

fn keys(text: &str) -> KeySequence {
    text.parse().expect("a sequence")
}

fn fresh() {
    set_rebound_keys(ReboundKeys::default());
    set_character_shortcuts(true);
}

fn in_force(command: Edit) -> Vec<String> {
    let keys = AnyCommand::from(command).keys();
    keys.iter().map(ToString::to_string).collect()
}

#[test]
fn a_command_shows_the_keys_a_person_gave_it_until_its_own_are_given_back() {
    fresh();
    let save = AnyCommand::from(Edit::Save);
    let shown = memo({
        let save = save.clone();
        move || save.shown_keys().map(|keys| keys.to_string())
    });
    let shown = || untrack(|| shown.get());
    assert_eq!(shown().as_deref(), Some("Mod+S"));
    rebind_command(&save, vec![keys("Mod+K S")]);
    assert_eq!(shown().as_deref(), Some("Mod+K S"));
    rebind_command(&save, vec![]);
    assert_eq!(shown(), None);
    restore_command_keys(&save);
    assert_eq!(shown().as_deref(), Some("Mod+S"));
}

#[test]
fn only_what_differs_from_the_declared_keys_is_held() {
    fresh();
    let save = AnyCommand::from(Edit::Save);
    rebind_command(&save, vec![keys("F2")]);
    assert_eq!(
        peek_rebound_keys().get("edit.save"),
        Some(&[keys("F2")][..])
    );
    rebind_command(&save, vec![keys("Mod+S")]);
    assert!(peek_rebound_keys().is_empty());
}

#[test]
fn the_text_of_rebound_keys_reads_back_with_the_names_nothing_declares() {
    fresh();
    rebind_command(&Edit::Save.into(), vec![keys("Mod+K S"), keys("Ctrl++")]);
    rebind_command(&Edit::Find.into(), vec![]);
    let text = format!("{}plugin.run\tAlt+R\n", peek_rebound_keys());
    let read = ReboundKeys::parse(&text);
    assert_eq!(read.to_string(), text);
    set_rebound_keys(read);
    assert_eq!(in_force(Edit::Save), ["Mod+K S", "Ctrl+Plus"]);
    assert!(in_force(Edit::Find).is_empty());
    rebind_command(&Edit::Find.into(), vec![keys("F3")]);
    assert_eq!(
        peek_rebound_keys().get("plugin.run"),
        Some(&[keys("Alt+R")][..])
    );
}

#[test]
fn a_command_whose_kept_keys_cannot_be_read_keeps_its_own() {
    fresh();
    set_rebound_keys(ReboundKeys::parse(
        "edit.save\tHyper+S\nedit.find\tHyper+F\tF3\n",
    ));
    assert_eq!(in_force(Edit::Save), ["Mod+S"]);
    assert_eq!(in_force(Edit::Find), ["F3"]);
}

#[test]
fn shortcuts_that_begin_with_a_character_alone_can_be_turned_off() {
    fresh();
    set_character_shortcuts(false);
    assert_eq!(in_force(Edit::Find), ["Mod+F"]);
    assert!(in_force(Edit::GoToLine).is_empty());
    set_character_shortcuts(true);
    assert_eq!(in_force(Edit::Find), ["Mod+F", "/"]);
}

#[test]
fn keys_conflict_with_the_others_that_have_them_begin_them_or_go_on_from_them() {
    fresh();
    let all = AnyCommand::all_of::<Edit>();
    let save = AnyCommand::from(Edit::Save);
    let conflicts = |text: &str| -> Vec<String> {
        save.conflicts(&keys(text), &all)
            .iter()
            .map(|command| command.name().into_owned())
            .collect()
    };
    assert_eq!(conflicts("Mod+F"), ["edit.find"]);
    assert_eq!(conflicts("Mod+F S"), ["edit.find"]);
    assert_eq!(conflicts("G"), ["edit.go_to_line"]);
    assert!(conflicts("Mod+S").is_empty(), "its own are no conflict");
    rebind_command(&Edit::Find.into(), vec![keys("F3")]);
    assert!(conflicts("Mod+F").is_empty(), "nothing has them now");
    assert_eq!(conflicts("F3"), ["edit.find"]);
}
