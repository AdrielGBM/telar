[logic]
use telar_components::{SwitchProps, switch};

use crate::inspect::Inspection;
use crate::strings::{self, MEASURE, OUTLINE};
use crate::workbench::WORKBENCH_GRID;

/// The switches for the marks drawn over what is inspected: every component's box, and the selected one's size and distances.
pub struct Props {
    /// What the marks are drawn over.
    pub inspection: Inspection,
}

[view]
row align:center gap:(WORKBENCH_GRID * 2.0)
    switch selected:props.inspection.outline label:(strings::text(OUTLINE))
    switch selected:props.inspection.measure label:(strings::text(MEASURE))
