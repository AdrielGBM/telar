[logic]
use telar::{Axis, Movable, use_theme_tokens};
use telar_components::{PaneLimit, PaneSize, SizedPane, SplitPaneProps, split_pane};

use crate::panels::HEADER_HEIGHT;
use crate::state::{PANEL_MAX_FRACTION, PANEL_MIN_SIZE, PanelPosition, WorkshopState};
use crate::strings::{self, RESIZE_PANELS};

/// The canvas area and the panels, `gap` off the sidebar while it stands beside them: stacked when the panels sit below and side by side when they sit to the right, with the panels keeping their size as the window changes. In a window too narrow for the sidebar the panels sit below wherever they were put: beside a canvas that narrow they would leave it no room.
///
/// Both are built once, and every arrangement only places them: crossing the sidebar's breakpoint or moving the panels to another edge rebuilds the split between them, and the canvas keeps its mounted preview, its play and everything shown in it.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub gap: f32,
    pub canvas: Children,
    pub panels: Children,
}

let (state, gap) = (props.state, props.gap);
let (canvas, panels) = (Movable::of(props.canvas)?, Movable::of(props.panels)?);
let (sidebar, position) = (state.sidebar(), state.panel_position());
let placed = memo(move || match sidebar.in_drawer() {
    true => PanelPosition::Bottom,
    false => position.get(),
});
let inset = move || match sidebar.is_open() && !sidebar.in_drawer() {
    true => gap,
    false => 0.0,
};

[view]
col grow:1 min_width:0 min_height:0 pad_start:(inset())
    col grow:1 min_width:0 min_height:0
        match $placed
            PanelPosition::Bottom
                view split with:(Axis::Vertical, HEADER_HEIGHT + 2.0 * use_theme_tokens().border_width())
            PanelPosition::Right
                view split with:(Axis::Horizontal, 0.0)

[view "split" with:(orientation: Axis, folded_to: f32)]
split_pane orientation:orientation sized:SizedPane::Second pane_size:(PaneSize::Px(state.panel_size().into())) min:(PaneLimit::Px(PANEL_MIN_SIZE)) max:(PaneLimit::Fraction(PANEL_MAX_FRACTION)) collapsed:(state.panel_collapsed()) collapsed_size:folded_to divider:false radius:$theme.radius_control label:(strings::text(RESIZE_PANELS))
    outlet canvas slot:"first" grow:1 min_width:0 min_height:0
    outlet panels slot:"second" grow:1 min_width:0 min_height:0
