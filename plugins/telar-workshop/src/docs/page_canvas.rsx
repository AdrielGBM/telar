[logic]
use telar::Template;
use telar::preview::PreviewEntry;

use crate::canvas::failure_card::{FailureCardProps, failure_card};
use crate::canvas::states::Failure;
use crate::docs::framed_canvas::{FramedCanvasProps, framed_canvas};
use crate::docs::start;
use crate::state::WorkshopState;

/// A preview mounted on a canvas of its own in the page, in the environment the toolbar sets, or why it could not be.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
}

let (state, entry) = (props.state, props.entry);
let started = start(&state, &entry);

[view]
match started
    Ok(ctx)
        framed_canvas state:(state.clone()) entry:entry ctx:ctx
            failure_card slot:"failure" with:failure state:(state.clone()) entry:entry failure:failure
    Err(failure)
        failure_card state:(state.clone()) entry:entry failure:failure
