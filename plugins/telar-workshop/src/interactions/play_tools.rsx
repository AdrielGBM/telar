[logic]
use telar_components::{ButtonProps, SwitchProps, button, switch};
use telar_devtools::WORKBENCH_GRID;

use crate::interactions::replay;
use crate::state::WorkshopState;
use crate::strings::{self, BACK_TO_LIVE, REPLAY, RUN_ON_MOUNT};

/// What acts on the play, for the end of the strip while its panel is shown: the way back to live while a step is shown, whether the play runs as its canvas mounts, and a replay.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let interactions = state.interactions().clone();
let auto_run = interactions.auto_run();
let is_picked = {
    let interactions = interactions.clone();
    memo(move || interactions.picked().is_some())
};

[view]
row align:center gap:(WORKBENCH_GRID * 1.5)
    row
        if $is_picked
            button label:(strings::text(BACK_TO_LIVE)) variant:ghost on_press:(move |_| interactions.back_to_live())
    switch selected:auto_run label:(strings::text(RUN_ON_MOUNT))
    button label:(strings::text(REPLAY)) on_press:(move |_| replay(&state))
