[logic]
use telar_components::{PaneLimit, PaneSize, SizedPane, SplitPaneProps, split_pane};

use super::count_mounted;
use super::inspector::{FACTS, details_size, facing, name, selected, tree_items};
use super::node_tree::{NodeTreeProps, node_tree};
use crate::inspect::Inspection;
use crate::strings::{self, COMPONENTS, DETAILS, NOTHING_SELECTED, RESIZE_DETAILS};
use crate::workbench::WORKBENCH_GRID;

const DETAILS_MAX_FRACTION: f32 = 0.7;
const LABEL_WIDTH: f32 = 88.0;

/// The components of what `inspection` reads, nested as they are mounted, over the selected one's details: its name, depth, position, size and box model.
pub struct Props {
    /// What the panel reads.
    pub inspection: Inspection,
}

let inspection = props.inspection;
count_mounted(inspection.inspecting);
let laid = signal(Rect::default());
let orientation = memo(move || facing(laid.get()));
let items = memo(move || inspection.nodes.with(|nodes| tree_items(nodes)));
let chosen = memo(move || inspection.selected_node().is_some());

[style]
use crate::styles::{mono, muted};

[view]
col grow:1 min_width:0 min_height:0 track_rect:laid
    match $orientation as facing key *facing
        orientation
            let orientation = orientation.peek()
            let (size, min) = details_size(inspection, orientation)
            split_pane orientation:orientation sized:SizedPane::Second pane_size:(PaneSize::Px(size.into())) min:(PaneLimit::Px(min))
                    max:(PaneLimit::Fraction(DETAILS_MAX_FRACTION)) label:(strings::text(RESIZE_DETAILS))
                node_tree slot:"first" items:items selected:inspection.selected expanded:inspection.expanded label:COMPONENTS
                col slot:"second" grow:1 min_width:0 min_height:0 gap:WORKBENCH_GRID pad:(WORKBENCH_GRID * 1.5) role:section
                        a11y_label:(strings::text(DETAILS))
                    if $chosen
                        col gap:(WORKBENCH_GRID / 2.0)
                            text @mono "{selected(inspection, name)}" font_weight:semibold
                            for (label, describe) in FACTS
                                row align:center gap:WORKBENCH_GRID
                                    text @muted "{strings::text(&label)}" width:LABEL_WIDTH shrink:0
                                    row dir:ltr
                                        text @mono "{selected(inspection, describe)}"
                    else
                        text @muted "{strings::text(NOTHING_SELECTED)}"
