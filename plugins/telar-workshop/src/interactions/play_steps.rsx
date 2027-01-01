[logic]
use telar::{NodeId, RovingAxis, RovingGroup};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::interactions::play_step::{PlayStepProps, play_step};
use crate::interactions::run::listed;
use crate::interactions::{Interactions, verdict_color, verdict_text};
use crate::strings::{self, PLAY_STEPS};

/// The last run's verdict over its steps, oldest first. A reader hears a replay's verdict as it changes, without going to find it.
///
/// The steps that left a frame are one Tab stop, on the step picked or the first, whose arrows, Home and End take the keyboard to the next of them and pick it.
pub(crate) struct Props {
    pub interactions: Interactions,
}

let interactions = props.interactions;
let list = signal(None::<NodeId>);
let framed = RovingGroup::new(RovingAxis::Vertical, move || list.get());
let steps = {
    let interactions = interactions.clone();
    move || interactions.run().map(listed).unwrap_or_default()
};
let verdict = {
    let interactions = interactions.clone();
    move || {
        interactions
            .run()
            .as_ref()
            .map(verdict_text)
            .unwrap_or_default()
    }
};
let color = {
    let interactions = interactions.clone();
    move || match interactions.run() {
        Some(run) => verdict_color(run.verdict()),
        None => use_workbench_tokens().text_muted,
    }
};

[view]
col grow:1 min_width:0 min_height:0
    row shrink:0 pad_x:(WORKBENCH_GRID * 1.5) pad_y:WORKBENCH_GRID role:status
        text "{verdict()}" min_width:0 font_weight:semibold color:(color())
    scroll grow:1 a11y_label:(strings::text(PLAY_STEPS))
        col role:list a11y_label:(strings::text(PLAY_STEPS)) track_node_id:list
            for listed in steps() key (listed.mount, listed.ran, listed.index)
                play_step interactions:(interactions.clone()) framed:(framed.clone()) listed:(listed.peek())
