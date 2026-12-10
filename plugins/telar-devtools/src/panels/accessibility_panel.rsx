[logic]
use super::accessibility::{rows, summary};
use super::count_mounted;
use super::node_tree::{NodeTreeProps, node_tree};
use crate::inspect::Inspection;
use crate::strings::ACCESSIBILITY;
use crate::workbench::WORKBENCH_GRID;

/// What the accessibility checks found in what `inspection` reads, over everything a reader is told about it, in reading order. Choosing a row marks where it is.
///
/// While one is mounted the inspection reads the audit; with none, nothing pays for it.
pub struct Props {
    /// What the panel reads.
    pub inspection: Inspection,
}

let inspection = props.inspection;
count_mounted(inspection.auditing);
let items = memo(move || rows(inspection));

[style]
use crate::styles::muted;

[view]
col grow:1 min_width:0 min_height:0
    row shrink:0 align:center pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
        text @muted "{summary(inspection)}"
    node_tree items:items selected:inspection.access_selected expanded:inspection.access_expanded label:ACCESSIBILITY
