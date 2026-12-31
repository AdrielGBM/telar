[logic]
use telar_components::{PaneLimit, PaneSize, SplitPaneProps, split_pane};

use super::Model;
use super::drawer_panel::{DrawerPanelProps, drawer_panel};
use super::failure_shown::{FailureShownProps, failure_shown};
use super::stats::{StatsProps, stats};
use crate::strings::{self, RESIZE_INSPECTOR};
use crate::workbench::WORKBENCH_GRID;

const DRAWER_MIN_WIDTH: f32 = 220.0;
const DRAWER_MAX_FRACTION: f32 = 0.6;

/// The inspector drawer, beside the part of the app it leaves showing, with a failure's panel centered in it and the stats in a corner of it. In a window narrower than the theme's `breakpoint_narrow`, a phone's, it takes the whole width with a failure's panel over it, and the stats are back once it is closed.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;
let narrow = memo(|| use_surface_width() < use_theme_tokens().breakpoint_narrow());

[view]
col width:100% height:100% input_transparent
    if $narrow
        drawer_panel model:model grow:1 min_width:0 min_height:0
        failure_shown model:model beside_drawer:true absolute:fill
    else
        split_pane pane_size:(PaneSize::Px(model.drawer_width.into())) min:(PaneLimit::Px(DRAWER_MIN_WIDTH)) max:(PaneLimit::Fraction(DRAWER_MAX_FRACTION))
                collapsible:false label:(strings::text(RESIZE_INSPECTOR)) grow:1 min_height:0
            drawer_panel slot:"first" model:model grow:1 min_width:0 min_height:0
            col slot:"second" grow:1 pad:WORKBENCH_GRID
                failure_shown model:model beside_drawer:true grow:1 min_height:0
                stats model:model beside_drawer:true
