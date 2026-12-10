[logic]
use super::Model;
use super::drawer::{DrawerProps, drawer};
use super::failure_shown::{FailureShownProps, failure_shown};
use super::stats::{StatsProps, stats};
use crate::panels::{InspectionMarksProps, inspection_marks};

/// Everything the overlay draws over the app, each in a layer of its own that lets the pointer through wherever what it holds does not take it: the inspector's marks and its drawer while it is open, the stats in their corner and the panel of a failure while it is closed. The marks lie over the whole window, on what they mark; the rest stands clear of the bars and the notch the system keeps on its edges.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;
let kept = memo(use_safe_area_insets);

[view]
col width:100% height:100%
    col absolute:fill input_transparent
        if model.inspector_open.get()
            inspection_marks inspection:model.inspection
    // The overlay always reads left to right, so its start is the window's left.
    col absolute input_transparent inset_top:($kept.top) inset_bottom:($kept.bottom)
            inset_start:($kept.left) inset_end:($kept.right)
        row absolute:fill input_transparent
            if model.inspector_open.get()
                drawer model:model
        stats model:model beside_drawer:false
        failure_shown model:model beside_drawer:false absolute:fill
