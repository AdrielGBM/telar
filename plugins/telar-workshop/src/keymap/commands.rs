//! The command menu: every preview by its title and name, then every action with its shortcut, found by typing part of either.

use std::rc::Rc;
use std::sync::Arc;

use telar::{Children, KeySequence, LayoutError, LayoutItem, Reactive};
use telar_components::{CommandMenuProps, GroupProps, ItemProps, command_menu, group, item};

use super::{ACTIONS, Action, GROUPS, Keymap, preview_command};
use crate::sidebar::listed;
use crate::state::WorkshopState;
use crate::strings::{self, FIND, PREVIEWS};

pub(super) fn menu(keymap: &Keymap) -> Result<Box<dyn LayoutItem>, LayoutError> {
    command_menu(
        CommandMenuProps::props()
            .control(keymap.commands)
            .placeholder(Reactive::of(|| strings::text(FIND)))
            .children(rows(keymap))
            .build(),
    )
}

/// One row the command menu lists: the command it runs, what it is called, the other words it is found by, and the keys shown beside it.
#[derive(Clone)]
pub(super) struct Listed {
    pub(super) id: Arc<str>,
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
            id: preview_command(&entry),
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
                id: action.id().into(),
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

/// The command menu's rows, read from the workshop each time it opens, each running its command through `keymap`.
fn rows(keymap: &Keymap) -> Children {
    let keymap = keymap.clone();
    Children::new(move || {
        sections(&keymap.state)
            .into_iter()
            .map(|section| {
                let keymap = keymap.clone();
                let listed: Rc<[Listed]> = section.rows.into();
                let rows = Children::new(move || {
                    listed
                        .iter()
                        .map(|listed| row(&keymap, listed.clone()))
                        .collect()
                });
                group(
                    GroupProps::props()
                        .label(section.heading)
                        .children(rows)
                        .build(),
                )
            })
            .collect()
    })
}

fn row(keymap: &Keymap, listed: Listed) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let Listed {
        id,
        label,
        keywords,
        shortcut,
    } = listed;
    let keymap = keymap.clone();
    item(
        ItemProps::props()
            .label(label)
            .keywords(keywords)
            .maybe_shortcut(shortcut)
            .on_press(move || keymap.run_command(&id))
            .build(),
    )
}
