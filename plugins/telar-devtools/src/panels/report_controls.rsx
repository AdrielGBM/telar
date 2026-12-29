[logic]
use telar::backend::PanelControl;

use super::report_control::{ReportControlProps, report_control};
use crate::state::Panels;
use crate::workbench::WORKBENCH_GRID;

/// What can be done from a panel, or to a row of one.
pub(crate) struct Props {
    pub panels: Panels,
    pub controls: Memo<Vec<PanelControl>>,
}

let panels = props.panels;
let controls = props.controls;
let numbered = memo(move || controls.get().into_iter().enumerate().collect::<Vec<_>>());

[view]
row wrap gap:WORKBENCH_GRID align:center min_width:0
    for control in $numbered key (control.0, matches!(control.1, PanelControl::Switch { .. }))
        report_control panels:panels control:(memo(move || $control.1))
