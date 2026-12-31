[logic]
use telar::{Tone, Variant};
use telar_components::{ButtonProps, TabProps, TabsAppearance, TabsProps, button, tab, tabs};

use super::{DrawerTab, Model};
use crate::panels::{
    AccessibilityPanelProps, InspectionTogglesProps, InspectorPanelProps, StatePanelProps,
    accessibility_panel, inspection_toggles, inspector_panel, state_panel,
};
use crate::strings::{self, ACCESSIBILITY, CLOSE, COMPONENTS, INSPECTOR, NODES, STATE};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens};

/// What the drawer holds, filling the box it is placed in: the shared inspection panels over the whole window, the components with their box model, what a reader is told or the state a panel says, one tab at a time.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;
let inspection = model.inspection;

[style]
use crate::styles::muted;

[view]
col grow:1 min_width:0 min_height:0 fill:(use_workbench_tokens().panel_background)
        stroke:(use_workbench_tokens().border_subtle) stroke_width:1 input_opaque role:complementary
        a11y_label:(strings::text(INSPECTOR))
    row shrink:0 align:center gap:WORKBENCH_GRID pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
        text "{strings::text(INSPECTOR)}" font_weight:semibold
        text @muted "{strings::text_count(NODES, inspection.nodes().len())}" grow:1
        button label:(strings::text(CLOSE)) variant:ghost tone:ink on_press:(move |_| model.inspector_open.set(false))
    tabs value:model.drawer_tab label:(strings::text(INSPECTOR)) appearance:TabsAppearance::Line grow:1 min_width:0 min_height:0
        tab value:DrawerTab::Components label:(strings::text(COMPONENTS))
            col grow:1 min_width:0 min_height:0
                row shrink:0 pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
                    inspection_toggles inspection:inspection
                inspector_panel inspection:inspection
        tab value:DrawerTab::Accessibility label:(strings::text(ACCESSIBILITY))
            accessibility_panel inspection:inspection
        tab value:DrawerTab::State label:(strings::text(STATE))
            state_panel panels:model.panels
