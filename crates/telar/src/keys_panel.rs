//! The panel of the shortcuts of a surface: the commands its keys run now, in the order a press asks them, and what became of the last presses.

use std::collections::HashMap;
use std::rc::Rc;

use platform_core::{Chord, KeyboardConvention, keyboard_convention};
use ui_core::{
    CommandAt, CommandBarrier, CommandScope, HeldKeys, KeyConflict, LiveCommand, PressOutcome,
    PressReport, peek_box, peek_held_keys, peek_live_keys, peek_surface_title, use_pending_keys,
    witness_presses,
};

use crate::KeySequence;
use crate::panels::{self, Entry, Panel, PanelCell, PanelTone, View};

/// Has every surface of the thread have a panel, from when a command is bound on it or a key pressed.
pub(crate) fn watch() {
    witness_presses(|| {
        let log = panels::register(|| KeysPanel);
        Rc::new(move |press| log.record(|| entry_of(&press)))
    });
}

struct KeysPanel;

impl Panel for KeysPanel {
    fn title(&self) -> String {
        match peek_surface_title().as_str() {
            "" => "Shortcuts".into(),
            title => format!("Shortcuts ({title})"),
        }
    }

    fn describe(&self, view: &mut View) {
        let convention = keyboard_convention();
        view.fact("Keys held", held(&peek_held_keys(), convention));
        if let Some(so_far) = use_pending_keys() {
            view.fact("Waiting after", so_far.text(convention));
        }
        let live = peek_live_keys();
        if live.commands.is_empty() {
            view.text("No command is bound where a key would find it now.");
            return;
        }
        view.table(["Command", "Keys", "Scope", "Box", "State"], |rows| {
            let mut times: HashMap<String, usize> = HashMap::new();
            for command in live.commands {
                let key = key_of(&command.command);
                let time = times.entry(key.clone()).or_default();
                *time += 1;
                let cells = [
                    command.label.as_str().into(),
                    either(&command.keys, convention).into(),
                    scope_of(&command).into(),
                    box_of(&command.command).into(),
                    state_of(&command),
                ];
                let mut row = match *time {
                    1 => rows.row(key, cells),
                    time => rows.row(format!("{key} #{time}"), cells),
                };
                let found = command.found.clone();
                row.button("Run", move || found.run())
                    .disabled(!command.is_enabled);
                row.detail(|view| tell_command(view, &command));
            }
        });
        if !live.conflicts.is_empty() {
            view.heading("Conflicts");
            tell_conflicts(view, &live.conflicts, convention);
        }
    }
}

fn tell_command(view: &mut View, command: &LiveCommand) {
    view.fact("Name", command.command.name.as_ref());
    view.fact("Runs again while held", command.repeats);
    if let Some(rect) = peek_box(command.command.at).rect {
        view.fact("Box position", format!("{:.0}, {:.0}", rect.x, rect.y));
        view.fact(
            "Box size",
            format!("{:.0} × {:.0}", rect.width, rect.height),
        );
    }
}

fn tell_conflicts(view: &mut View, conflicts: &[KeyConflict], convention: KeyboardConvention) {
    view.table(["Pressed", "Runs", "Never runs", "On"], |rows| {
        for (nth, conflict) in conflicts.iter().enumerate() {
            rows.row(
                format!("conflict {nth}"),
                [
                    conflict.keys.text(convention).into(),
                    conflict.runs.name.as_ref().into(),
                    conflict.instead_of.name.as_ref().into(),
                    conflict.lost.text(convention).into(),
                ],
            );
        }
    });
}

/// The row of a command, which a press that ran it is about: where one box binds it twice, of the first.
fn key_of(command: &CommandAt) -> String {
    let at: u64 = command.at.into();
    format!("{}@{at}", command.name)
}

fn either(keys: &[KeySequence], convention: KeyboardConvention) -> String {
    let keys: Vec<String> = keys.iter().map(|keys| keys.text(convention)).collect();
    match keys.is_empty() {
        true => "none".into(),
        false => keys.join(" or "),
    }
}

fn scope_of(command: &LiveCommand) -> &'static str {
    match command.scope {
        _ if command.is_read_by_box => "read by its box",
        CommandScope::Surface => "surface",
        CommandScope::Within => "within its box",
    }
}

/// The box a command is bound to, by what a reader hears it as.
fn box_of(command: &CommandAt) -> String {
    let told = peek_box(command.at);
    let role = told.role.as_ref().map_or("box", |role| role.as_str());
    match told.label {
        Some(label) => format!("{role} {label:?}"),
        None => role.into(),
    }
}

fn state_of(command: &LiveCommand) -> PanelCell {
    match command.is_enabled {
        true => PanelCell::state("enabled", PanelTone::Success),
        false => PanelCell::state("disabled", PanelTone::Warning),
    }
}

fn held(held: &HeldKeys, convention: KeyboardConvention) -> String {
    let HeldKeys {
        modifiers,
        keys,
        withheld,
    } = held;
    let mut names: Vec<String> = keys
        .iter()
        .map(|key| Chord::new(key.clone()).text(convention))
        .collect();
    names.sort();
    let modifiers = modifiers.keys(convention);
    let typed = match withheld {
        0 => None,
        1 => Some("one typed as text".to_owned()),
        typed => Some(format!("{typed} typed as text")),
    };
    let all: Vec<String> = modifiers.into_iter().chain(names).chain(typed).collect();
    match all.is_empty() {
        true => "none".into(),
        false => all.join(", "),
    }
}

fn entry_of(press: &PressReport) -> Entry {
    let convention = keyboard_convention();
    let readings: Vec<String> = press
        .readings
        .iter()
        .map(|chord| chord.text(convention))
        .collect();
    let what = match readings.is_empty() {
        true => "A key".into(),
        false => readings.join(" or "),
    };
    let (ended, about) = told(&press.outcome, convention);
    let entry = Entry::new(what).with(match press.is_repeat {
        true => format!("held down · {ended}"),
        false => ended,
    });
    match about {
        Some(command) => entry.about(key_of(command)),
        None => entry,
    }
}

/// What became of a press in words, and the command it was about.
fn told(outcome: &PressOutcome, convention: KeyboardConvention) -> (String, Option<&CommandAt>) {
    let ended = match outcome {
        PressOutcome::Ran(command) => return (format!("ran {}", command.name), Some(command)),
        PressOutcome::CannotRun(command) => {
            return (format!("{} is disabled", command.name), Some(command));
        }
        PressOutcome::Repeated(command) => {
            let ended = format!("a repeat, and {} runs once a press", command.name);
            return (ended, Some(command));
        }
        PressOutcome::KeptBack(command, barrier) => {
            let why = match barrier {
                CommandBarrier::Modal => "is behind a modal",
                CommandBarrier::Shut => "is on a box hidden or disabled",
                CommandBarrier::Focus => "answers only with the focus in its box",
            };
            return (format!("no one: {} {why}", command.name), Some(command));
        }
        PressOutcome::WentOn(so_far) => {
            return (format!("waiting after {}", so_far.text(convention)), None);
        }
        PressOutcome::TakenByFocus(role) => {
            return (format!("taken by the focused {}", role.as_str()), None);
        }
        PressOutcome::RepeatedStep => "a repeat of a key a sequence took",
        PressOutcome::WentNowhere => "ended the sequence, which goes on otherwise",
        PressOutcome::Typed => "typed as text",
        PressOutcome::TakenByPage => "taken by something else on the page",
        PressOutcome::CanceledDrag => "canceled the drag",
        PressOutcome::ClosedLayer => "closed the layer on top",
        PressOutcome::ConfirmedLayer => "confirmed the layer on top",
        PressOutcome::MovedFocus => "moved the focus",
        PressOutcome::SelectedText => "taken by the selected text",
        PressOutcome::Unbound => "no one: no command is bound on it",
    };
    (ended.into(), None)
}

#[cfg(test)]
#[path = "keys_panel.test.rs"]
mod tests;
