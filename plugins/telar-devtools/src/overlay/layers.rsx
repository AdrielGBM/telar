[logic]
use super::Model;
use super::drawer::{DrawerProps, drawer};
use super::failure_shown::{FailureShownProps, failure_shown};
use super::stats::{StatsProps, stats};
use crate::panels::{InspectionMarksProps, inspection_marks};

/// Everything the overlay draws over the app, each in a layer of its own that lets the pointer through wherever what it holds does not take it: the inspector's marks and its drawer while it is open, the stats in their corner and the panel of a failure while it is closed.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;

[view]
col width:100% height:100%
    col absolute:fill input_transparent
        if model.inspector_open.get()
            inspection_marks inspection:model.inspection
    row absolute:fill input_transparent
        if model.inspector_open.get()
            drawer model:model
    stats model:model beside_drawer:false
    failure_shown model:model beside_drawer:false absolute:fill
