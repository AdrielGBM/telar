[logic]
use telar_components::{ButtonProps, button};

use crate::empty_panel::{EmptyPanelProps, empty_panel};
use crate::empty_state::{Example, Snippet};
use crate::interactions::play_steps::{PlayStepsProps, play_steps};
use crate::interactions::{Panel, panel, replay};
use crate::state::WorkshopState;
use crate::strings::{
    self, NO_PLAY, NO_PLAY_HINT, NOTHING_SELECTED, PLAY_NEEDS_CANVAS, PLAY_NOT_RUN, SHOW_CANVAS,
};

const EXAMPLES: &[Example] = &[
    Example {
        language: Snippet::Rust,
        code: ".play(|canvas| {\n    canvas.click(by_role(Role::Button).named(\"Save\"))?;\n    canvas.expect_action(\"on_press\", 1)\n})",
    },
    Example {
        language: Snippet::Rsx,
        code: "[play]\ncanvas.click(by_role(Role::Button).named(\"Save\"))?;\ncanvas.expect_action(\"on_press\", 1)?;",
    },
];

/// What the play of the selected preview came to, step by step, or why there is nothing to show of it. The steps are built afresh with each canvas the play runs on.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let interactions = state.interactions().clone();
let shown = {
    let state = state.clone();
    memo(move || panel(&state))
};

[view]
col grow:1 min_width:0 min_height:0
    match shown.get()
        Panel::NothingSelected
            empty_panel title:NOTHING_SELECTED grow:1 min_width:0 min_height:0
        Panel::NoPlay
            empty_panel title:NO_PLAY about:(Some(NO_PLAY_HINT)) examples:EXAMPLES grow:1 min_width:0 min_height:0
        Panel::NeedsCanvas
            empty_panel title:PLAY_NEEDS_CANVAS grow:1 min_width:0 min_height:0
                button label:(strings::text(SHOW_CANVAS)) on_press:(move |_| replay(&state))
        Panel::NotRun
            empty_panel title:PLAY_NOT_RUN grow:1 min_width:0 min_height:0
        Panel::Steps(_)
            play_steps interactions:(interactions.clone()) grow:1 min_width:0 min_height:0
