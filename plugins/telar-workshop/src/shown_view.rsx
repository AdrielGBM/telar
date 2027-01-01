[logic]
use crate::canvas::canvas_area::{CanvasAreaProps, canvas_area};
use crate::docs::docs_view::{DocsViewProps, docs_view};
use crate::matrix::matrix_view::{MatrixViewProps, matrix_view};
use crate::state::{ViewMode, WorkshopState};

/// The selected preview on its canvas, its matrix, or its component's docs page, as the view says.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let view = state.view();

[view]
col grow:1 min_width:0 min_height:0
    match $view
        ViewMode::Canvas
            canvas_area state:(state.clone()) grow:1 min_width:0 min_height:0
        ViewMode::Matrix
            matrix_view state:(state.clone()) grow:1 min_width:0 min_height:0
        ViewMode::Docs
            docs_view state:(state.clone()) grow:1 min_width:0 min_height:0
