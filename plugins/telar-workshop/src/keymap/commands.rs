//! The command menu: every preview by its title and name, then every action with its shortcut, found by typing part of either.

use telar::__markup::{MarkupCall, markup};
use telar::preview::PreviewEntry;
use telar::{AnyCommand, LayoutError, LayoutItem, Reactive};
use telar_components::{
    CommandMenuProps, GroupProps, ItemProps, Rows, SeparatorProps, command_menu, command_rows,
    group, item, separator,
};

use super::{Action, Keymap};
use crate::sidebar::listed;
use crate::strings::{self, COMMAND_MENU, FIND, PREVIEWS};

pub(super) fn menu(keymap: &Keymap) -> Result<Box<dyn LayoutItem>, LayoutError> {
    command_menu(
        CommandMenuProps::props()
            .label(Reactive::of(|| strings::text(COMMAND_MENU)))
            .open(keymap.commands)
            .placeholder(Reactive::of(|| strings::text(FIND)))
            .on_activate({
                let state = keymap.state.clone();
                move |id: &'static str| {
                    state.select(id);
                }
            })
            .children(rows(keymap))
            .build(),
    )
}

/// The previews in the order the sidebar lists them, each named by its id, then the actions but the one that opens the menu, under their groups.
fn rows(keymap: &Keymap) -> Rows<&'static str> {
    let state = keymap.state.clone();
    let previews = markup(move |rows| {
        listed(state.entries(), "")
            .iter()
            .try_for_each(|entry| MarkupCall::call(rows, preview_row(entry), item))
    });
    let previews = GroupProps::props()
        .label(strings::reactive(PREVIEWS))
        .children(previews)
        .build();
    let mut actions = AnyCommand::all_of::<Action>();
    actions.retain(|action| *action != Action::Find.into());
    [
        Rows::row(previews, group),
        Rows::row(SeparatorProps::props().build(), separator),
        command_rows(actions),
    ]
    .into_iter()
    .collect()
}

fn preview_row(entry: &PreviewEntry) -> ItemProps<&'static str> {
    let words = entry
        .tags
        .iter()
        .copied()
        .chain([entry.component, entry.id]);
    ItemProps::props()
        .key(entry.id)
        .label(format!("{} / {}", entry.title, entry.name))
        .keywords(words.map(str::to_owned).collect::<Vec<_>>())
        .build()
}
