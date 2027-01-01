[logic]
use telar::backend::SourceSpot;
use telar::open_source;
use telar::preview::PreviewEntry;
use telar_components::{ButtonProps, button};
use telar_devtools::{FailurePanelProps, failure_panel};

use crate::canvas::states::Failure;
use crate::state::WorkshopState;
use crate::strings::{self, REMOUNT};

/// How wide the panel may get.
const PANEL_MAX_WIDTH: f32 = 560.0;

/// What a failed preview's canvas shows, in the workbench theme rather than the application's: what failed, as one error placed where the preview is written with the lines around it, and after a panic a way to mount it afresh.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
    pub failure: Failure,
}

let (state, failure) = (props.state, props.failure);
let error = failure.error(&props.entry);
let heading = failure.heading();
let detail = failure.detail();
let open = |spot: SourceSpot| {
    open_source(&spot);
};

[view]
if failure.is_panic()
    failure_panel title:(strings::text(heading)) errors:(vec![error.clone()]) text:(detail.clone()) on_open_source:open max_width:PANEL_MAX_WIDTH
        button slot:"action" label:(strings::text(REMOUNT)) variant:ghost tone:ink on_press:(move |_| state.remount())
else
    failure_panel title:(strings::text(heading)) errors:(vec![error.clone()]) text:(detail.clone()) on_open_source:open max_width:PANEL_MAX_WIDTH
