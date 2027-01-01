[logic]
use telar::RwSignal;
use telar::preview::PreviewEntry;
use telar_components::{
    CommandMenuProps, GroupProps, ItemProps, SeparatorProps, command_menu, group, item,
    separator,
};

use crate::keymap::{Found, grouped_actions};
use crate::sidebar::listed;
use crate::state::WorkshopState;
use crate::strings::{self, COMMAND_MENU, FIND, PREVIEWS};

/// The command menu: every preview by its title and name, in the order the sidebar lists them, then every action but the one that opens the menu, with its shortcut, under their groups, found by typing part of either.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub open: RwSignal<bool>,
}

let (state, open) = (props.state, props.open);
let activate = {
    let state = state.clone();
    move |found: Found| {
        if let Found::Preview(id) = found {
            state.select(id);
        }
    }
};
let previews = move || listed(state.entries(), "");
let keywords = |entry: &PreviewEntry| {
    entry
        .tags
        .iter()
        .copied()
        .chain([entry.component, entry.id])
        .map(str::to_owned)
        .collect::<Vec<_>>()
};

[view]
command_menu label:(strings::text(COMMAND_MENU)) open:open placeholder:(strings::text(FIND)) on_activate:activate
    group label:(strings::text(PREVIEWS))
        for entry in previews()
            item key:(Found::Preview(entry.id)) label:"{entry.title} / {entry.name}" keywords:(keywords(&entry))
    for (heading, actions) in grouped_actions()
        separator
        group label:heading
            for action in actions
                item key:(Found::Action(action)) command:action
