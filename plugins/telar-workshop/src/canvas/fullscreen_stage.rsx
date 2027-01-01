[logic]
use std::rc::Rc;

use telar::NestedCanvas;
use telar_devtools::{InspectionMarksProps, inspection_marks};

use crate::canvas::surface_frame::{SurfaceFrameProps, surface_frame};
use crate::interactions::frame_layer::{FrameLayerProps, frame_layer};
use crate::state::WorkshopState;

/// The stage of a fullscreen preview: its canvas edge to edge, with no frame.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub canvas: Rc<NestedCanvas>,
}

let (state, canvas) = (props.state, props.canvas);

[view]
col grow:1 min_width:0 min_height:0 width:100%
    surface_frame canvas:canvas grow:1 min_width:0 min_height:0 width:100%
    frame_layer state:(state.clone())
    inspection_marks inspection:(state.inspection())
