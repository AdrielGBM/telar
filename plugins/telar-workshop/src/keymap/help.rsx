[logic]
use telar::{CommandScope, DeclaredCommand, RwSignal, commands_from};
use telar_components::{DialogProps, KbdProps, dialog, kbd};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use super::{Action, grouped};
use crate::strings::{self, KEYBOARD_SHORTCUTS};

/// The shortcuts overlay `?` opens: every action that has a shortcut, under its group, with its keys on caps.
pub struct Props {
    pub open: RwSignal<bool>,
}

const WIDTH: f32 = WORKBENCH_GRID * 52.0;

/// Each group that has an action with a shortcut, with those actions in the order the command menu lists them.
fn sections() -> Vec<(String, Vec<Action>)> {
    grouped()
        .into_iter()
        .map(|(group, mut actions)| {
            actions.retain(|action| !action.keys().is_empty());
            (group, actions)
        })
        .filter(|(_, actions)| !actions.is_empty())
        .collect()
}

let open = props.open;
let closes = commands_from(
    CommandScope::Surface,
    || vec![Action::Shortcuts],
    move |_: Action| open.set(false),
);

[view]
dialog open:open title:(strings::reactive(KEYBOARD_SHORTCUTS))
    col commands:(closes.clone()) width:WIDTH gap:(WORKBENCH_GRID / 2.0)
        for (group, actions) in sections()
            text "{group}" margin_top:WORKBENCH_GRID font_weight:semibold color:(use_workbench_tokens().text_muted)
            for action in actions
                row align:center gap:WORKBENCH_GRID
                    text "{action.label()}" grow:1 min_width:0
                    for keys in action.keys()
                        kbd shortcut:keys
