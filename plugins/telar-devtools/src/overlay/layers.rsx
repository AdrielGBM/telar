[logic]
use super::Model;
use super::drawer::{DrawerProps, drawer};
use super::failure_shown::{FailureShownProps, failure_shown};
use super::stats::{StatsProps, stats};
use crate::panels::{InspectionMarksProps, inspection_marks};

/// Everything the overlay draws over the app, against the window whatever scrolls under it, each part letting the pointer through wherever what it holds does not take it: the inspector's marks and its drawer while it is open, the stats in their corner and the panel of a failure while it is closed. The marks lie over the whole window, on what they mark; the rest stands clear of the bars and the notch the system keeps on its edges.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;
let kept = memo(use_safe_area_insets);
let sides = memo(move || {
    let kept = kept.get();
    match use_direction().is_rtl() {
        true => (kept.right, kept.left),
        false => (kept.left, kept.right),
    }
});

[view]
layer
    col absolute:fill input_transparent
        if model.inspector_open.get()
            inspection_marks inspection:model.inspection
    col absolute input_transparent inset_top:($kept.top) inset_bottom:($kept.bottom)
            inset_start:(sides.get().0) inset_end:(sides.get().1)
        row absolute:fill input_transparent
            if model.inspector_open.get()
                drawer model:model
        stats model:model beside_drawer:false
        failure_shown model:model beside_drawer:false absolute:fill
