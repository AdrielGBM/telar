[logic]
use telar_devtools::use_workbench_tokens;

use crate::canvas::canvas_area::{CanvasAreaProps, canvas_area};
use crate::shell::{ShellProps, shell};
use crate::state::WorkshopState;
use crate::top_bar::Frame;

/// The whole workshop, or the canvas alone while its address asks for no chrome.
pub(crate) struct Props {
    pub state: WorkshopState,
    /// The name the top bar shows; the workshop's own without one.
    #[props(default)]
    pub project_name: Option<String>,
}

let (state, project_name) = (props.state, props.project_name);
let chrome = state.chrome();

[view]
col width:100% height:100%
    if $chrome
        shell state:(state.clone()) project_name:(project_name.clone()) frame:Frame::CURRENT
    else
        col grow:1 min_width:0 min_height:0 fill:(use_workbench_tokens().canvas_backdrop)
            canvas_area state:(state.clone()) bare grow:1 min_width:0 min_height:0
