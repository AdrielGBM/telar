[logic]
use telar::{AnyCommand, CommandScope, RwSignal, commands_from};
use telar_components::{CommandHelpProps, DialogProps, command_help, dialog};

use super::Action;
use crate::strings::{self, KEYBOARD_SHORTCUTS};

/// The shortcuts overlay `?` opens: every action that has a shortcut, under its group, with its keys on caps.
pub struct Props {
    pub open: RwSignal<bool>,
}

let open = props.open;
let closes = commands_from(
    CommandScope::Surface,
    || vec![Action::Shortcuts],
    move |_: Action| open.set(false),
);

[view]
dialog open:open title:(strings::reactive(KEYBOARD_SHORTCUTS))
    col commands:(closes.clone()) width:100% align:stretch
        command_help commands:(AnyCommand::all_of::<Action>())
