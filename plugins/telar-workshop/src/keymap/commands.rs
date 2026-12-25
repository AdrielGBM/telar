//! The command menu: every preview by its title and name, then every action with its shortcut, found by typing part of either.

use std::rc::Rc;

use telar::__markup::{MarkupCall, markup};
use telar::{KeySequence, LayoutError, LayoutItem, Reactive};
use telar_components::{
    CommandMenuProps, GroupProps, ItemProps, Rows, SeparatorProps, command_menu, group, item,
    separator,
};

use super::{ACTIONS, Action, Command, GROUPS, Keymap};
use crate::sidebar::listed;
use crate::state::WorkshopState;
use crate::strings::{self, COMMAND_MENU, FIND, PREVIEWS};

pub(super) fn menu(keymap: &Keymap) -> Result<Box<dyn LayoutItem>, LayoutError> {
    command_menu(
        CommandMenuProps::props()
            .label(Reactive::of(|| strings::text(COMMAND_MENU)))
            .open(keymap.commands)
            .placeholder(Reactive::of(|| strings::text(FIND)))
            .on_activate({
                let keymap = keymap.clone();
                move |command| keymap.run_command(command)
            })
            .children(rows(keymap))
            .build(),
    )
}

/// One row the command menu lists: the command it runs, what it is called, the other words it is found by, and the keys shown beside it.
#[derive(Clone)]
pub(super) struct Listed {
    pub(super) command: Command,
    label: String,
    keywords: Vec<String>,
    shortcut: Option<KeySequence>,
}

/// The rows listed under one heading.
pub(super) struct Section {
    heading: String,
    pub(super) rows: Vec<Listed>,
}

/// What the command menu lists: the previews in the order the sidebar lists them, then the actions but the one that opens it, under their groups.
pub(super) fn sections(state: &WorkshopState) -> Vec<Section> {
    let previews = listed(state.entries(), "")
        .into_iter()
        .map(|entry| Listed {
            command: Command::Preview(entry.id),
            label: format!("{} / {}", entry.title, entry.name),
            keywords: entry
                .tags
                .iter()
                .copied()
                .chain([entry.component, entry.id])
                .map(str::to_owned)
                .collect(),
            shortcut: None,
        })
        .collect();
    let actions = GROUPS.into_iter().map(|heading| Section {
        heading: strings::text(heading),
        rows: ACTIONS
            .into_iter()
            .filter(|action| *action != Action::Find && action.group() == heading)
            .map(|action| Listed {
                command: Command::Run(action),
                label: strings::text(action.label()),
                keywords: Vec::new(),
                shortcut: action
                    .chords()
                    .first()
                    .and_then(|text| KeySequence::parse(text).ok()),
            })
            .collect(),
    });
    std::iter::once(Section {
        heading: strings::text(PREVIEWS),
        rows: previews,
    })
    .chain(actions)
    .collect()
}

/// The command menu's rows, read from the workshop each time it opens, each named by the command it runs, a heading over each section and a rule between them.
fn rows(keymap: &Keymap) -> Rows<Command> {
    let keymap = keymap.clone();
    markup(move |rows| {
        for (at, section) in sections(&keymap.state).into_iter().enumerate() {
            if at > 0 {
                MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
            }
            let listed: Rc<[Listed]> = section.rows.into();
            let held = markup(move |rows| {
                for listed in listed.iter() {
                    MarkupCall::call(rows, row(listed.clone()), item)?;
                }
                Ok(())
            });
            let section = GroupProps::props()
                .label(section.heading)
                .children(held)
                .build();
            MarkupCall::call(rows, section, group)?;
        }
        Ok(())
    })
}

fn row(listed: Listed) -> ItemProps<Command> {
    let Listed {
        command,
        label,
        keywords,
        shortcut,
    } = listed;
    ItemProps::props()
        .key(command)
        .label(label)
        .keywords(keywords)
        .maybe_shortcut(shortcut)
        .build()
}
