[logic]
use std::rc::Rc;

use telar::RwSignal;
use telar::preview::{MatrixCell, PreviewEntry};
use telar_devtools::{InspectionMarksProps, inspection_marks};

use crate::canvas::surface_frame::{SurfaceFrameProps, surface_frame};
use crate::matrix::Edited;
use crate::matrix::cell::{Status, Toolbar, follow_while_focused, mounted};
use crate::state::WorkshopState;

/// The preview of one cell on a canvas of its own, as `cargo telar test` mounts it, under the toolbar's settings, which the inspection panels follow and mark while the cell is focused; nothing for one that could not be mounted.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
    pub cell: MatrixCell,
    pub toolbar: Rc<Toolbar>,
    /// The args edited in the Controls panel, set under the cell's own.
    pub edited: Edited,
    /// Whether the cell runs the preview's play.
    pub plays: bool,
    /// Takes what the play and the accessibility checks came to.
    pub checks: RwSignal<Vec<Status>>,
    pub focused: Memo<bool>,
}

let (state, focused) = (props.state, props.focused);
let canvas = mounted(
    &props.entry,
    &props.cell,
    &props.toolbar,
    &props.edited,
    props.plays,
    props.checks,
);
if let Some(canvas) = &canvas {
    follow_while_focused(&state, focused, Rc::clone(canvas));
}

[view]
col
    if let Some(canvas) = canvas
        surface_frame canvas:canvas sized shrink:0
        col absolute:fill input_transparent
            if $focused
                inspection_marks inspection:(state.inspection())
