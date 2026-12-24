[logic]
use crate::navigation::tabs::tabs::{Panel, TabsContext};
use crate::shared;
use telar::focus::{self, FocusId};
use telar::{Axis, ControlSize, NodeId};

/// The space between the bar and the panel shown after it.
fn panel_gap(orientation: Axis, size: ControlSize) -> f32 {
    match orientation {
        Axis::Horizontal => shared::gap_md(size),
        Axis::Vertical => shared::gap_lg(size),
    }
}

/// The panel of one [`tab`](crate::tab), which its [`tabs`](crate::tabs) builds after the bar: built the first time the tab is chosen and kept from then on, hidden while another is.
pub(crate) struct Props<T: Clone + PartialEq + 'static> {
    /// What the panel holds, what it is called and the tab it belongs to.
    pub panel: Panel<T>,
    /// The bar whose chosen value shows it.
    pub tabs: TabsContext<T>,
}

let offered = props.panel;
let label = offered.label.clone();
let content = offered.content.clone();
let tabs = props.tabs;
let size = tabs.group.size;
let gap = panel_gap(tabs.group.orientation, size);
let (pad_top, pad_start) = match tabs.group.orientation {
    Axis::Horizontal => (gap, 0.0),
    Axis::Vertical => (0.0, gap),
};
let panel = signal(None::<FocusId>);
let panel_node = signal(None::<NodeId>);
tabs.shows(offered.tab, panel);
let shown = move || tabs.chosen(&offered.value);
let reach = move || {
    if let Some(node) = panel_node.peek() {
        focus::focus_first_in(node);
    }
};

[view]
lazy when:(shown()) grow:1 min_width:0 min_height:0
    col role:tabpanel a11y_label:$label reached_by:reach track_focus_id:panel track_node_id:panel_node
            grow:1 min_width:0 min_height:0 pad_top:pad_top pad_start:pad_start
        children content
