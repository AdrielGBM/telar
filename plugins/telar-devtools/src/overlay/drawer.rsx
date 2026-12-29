[logic]
use telar::{Tone, Variant};
use telar_components::{
    ButtonProps, PaneLimit, PaneSize, SplitPaneProps, TabProps, TabsAppearance, TabsProps,
    button, split_pane, tab, tabs,
};

use super::failure_shown::{FailureShownProps, failure_shown};
use super::stats::{StatsProps, stats};
use super::{DrawerTab, Model};
use crate::panels::{
    AccessibilityPanelProps, InspectionTogglesProps, InspectorPanelProps, StatePanelProps,
    accessibility_panel, inspection_toggles, inspector_panel, state_panel,
};
use crate::strings::{
    self, ACCESSIBILITY, CLOSE, COMPONENTS, INSPECTOR, NODES, RESIZE_INSPECTOR, STATE,
};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens};

const DRAWER_MIN_WIDTH: f32 = 220.0;
const DRAWER_MAX_FRACTION: f32 = 0.6;

/// The inspector drawer: the shared inspection panels over the whole window, the components with their box model, what a reader is told or the state a panel says, beside the part of the app it leaves showing, with a failure's panel centered in it and the stats in a corner of it.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;
let inspection = model.inspection;

[style]
use crate::styles::muted;

[view]
split_pane pane_size:(PaneSize::Px(model.drawer_width.into())) min:(PaneLimit::Px(DRAWER_MIN_WIDTH)) max:(PaneLimit::Fraction(DRAWER_MAX_FRACTION))
        collapsible:false label:(strings::text(RESIZE_INSPECTOR))
    col slot:"first" grow:1 min_width:0 min_height:0 fill:(use_workbench_tokens().panel_background)
            stroke:(use_workbench_tokens().border_subtle) stroke_width:1 input_opaque role:complementary
            a11y_label:(strings::text(INSPECTOR))
        row shrink:0 align:center gap:WORKBENCH_GRID pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
            text "{strings::text(INSPECTOR)}" font_weight:semibold
            text @muted "{strings::text_with(NODES, &inspection.nodes().len().to_string())}" grow:1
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
    col slot:"second" grow:1 pad:WORKBENCH_GRID
        failure_shown model:model beside_drawer:true grow:1 min_height:0
        stats model:model beside_drawer:true
