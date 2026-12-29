//! The command menu: every preview by its title and name, then every action with its shortcut, found by typing part of either.

use telar::__markup::{MarkupCall, markup};
use telar::preview::PreviewEntry;
use telar::{LayoutError, LayoutItem, Reactive};
use telar_components::{
    CommandMenuProps, GroupProps, ItemProps, Rows, SeparatorProps, command_menu, group, item,
    separator,
};

use super::{Action, Keymap, grouped};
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
    markup(move |rows| {
        let entries = listed(state.entries(), "");
        let previews = markup(move |rows| {
            for entry in &entries {
                MarkupCall::call(rows, preview_row(entry), item)?;
            }
            Ok(())
        });
        let previews = GroupProps::props()
            .label(strings::reactive(PREVIEWS))
            .children(previews)
            .build();
        MarkupCall::call(rows, previews, group)?;
        for (heading, actions) in grouped() {
            MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
            let held = markup(move |rows| {
                for action in &actions {
                    if *action != Action::Find {
                        let row = ItemProps::props().command(*action).build();
                        MarkupCall::call(rows, row, item)?;
                    }
                }
                Ok(())
            });
            let section = GroupProps::props().label(heading).children(held).build();
            MarkupCall::call(rows, section, group)?;
        }
        Ok(())
    })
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
