[logic]
use telar::preview::PreviewEntry;

use crate::canvas::failure_card::{FailureCardProps, failure_card};
use crate::canvas::grid_lines::{GridLinesProps, grid_lines};
use crate::canvas::mount::Mount;
use crate::canvas::mounted_canvas::{MountedCanvasProps, mounted_canvas};
use crate::canvas::no_previews::{NoPreviewsProps, no_previews};
use crate::canvas::states::Failure;
use crate::state::WorkshopState;

/// What fills the canvas pane the shell sizes: the selected preview on a canvas of its own, mounted afresh as another is selected or the canvas is remounted, or that there is none to select.
pub(crate) struct Props {
    pub state: WorkshopState,
    /// Leaves out the header and everything else that acts on the preview, for the workshop without its chrome: an embedding or an editor panel.
    #[props(default)]
    pub bare: bool,
}

let (state, bare) = (props.state, props.bare);
let is_empty = state.entries().is_empty();
let shown = {
    let state = state.clone();
    memo(move || {
        let remounts = state.remounts();
        state.selected().map(|entry| (entry, remounts))
    })
};

[view]
col grow:1 min_width:0 min_height:0 width:100%
    if is_empty
        no_previews
    else
        match $shown as shown key shown.map(|(entry, remounts)| (entry.id, remounts))
            Some((entry, _))
                let entry = entry.peek()
                view mounted with:(entry, Mount::start(&state, entry))
            None

[view "mounted" with:(entry: PreviewEntry, mounted: Result<Mount, Failure>)]
match mounted
    Ok(mount)
        mounted_canvas mount:mount bare:bare
            grid_lines slot:"grid" with:canvas settings:(state.canvas_settings()) canvas:canvas
            failure_card slot:"failure" with:failure state:(state.clone()) entry:entry failure:failure
    Err(failure)
        failure_card state:(state.clone()) entry:entry failure:failure
