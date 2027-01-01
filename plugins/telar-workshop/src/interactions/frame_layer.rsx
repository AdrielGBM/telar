[logic]
use telar_components::{ButtonProps, button};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::interactions::showing_step;
use crate::interactions::step_picture::{StepPictureProps, step_picture};
use crate::state::WorkshopState;
use crate::strings::{self, BACK_TO_LIVE};

/// What covers the live canvas while a step is picked: the frame that step left, which takes no input, under a bar naming the step, red when it failed, with the way back to live. Nothing otherwise.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let interactions = props.state.interactions().clone();
let shown = {
    let interactions = interactions.clone();
    memo(move || interactions.shown_key())
};

[style]
use crate::styles::mono;

[view]
col absolute:fill input_transparent
    col absolute:fill
        match $shown as shown key *shown
            _
                if let Some(shown) = interactions.shown()
                    let failed = shown.step.failed()
                    col absolute:fill align:start pad:WORKBENCH_GRID fill:(use_workbench_tokens().canvas_backdrop) input_opaque
                        step_picture frame:(shown.frame.clone()) index:shown.index absolute:fill
                        row align:center gap:WORKBENCH_GRID pad_x:WORKBENCH_GRID pad_y:(WORKBENCH_GRID / 2.0) max_width:100%
                                fill:(use_workbench_tokens().panel_background) stroke:(use_workbench_tokens().border_subtle) stroke_width:$theme.border_width radius:$theme.radius_control role:status
                            if failed
                                text @mono "{showing_step(&shown)}" min_width:0 color:$theme.error
                            else
                                text @mono "{showing_step(&shown)}" min_width:0
                            button label:(strings::text(BACK_TO_LIVE)) on_press:(move |_| interactions.back_to_live())
