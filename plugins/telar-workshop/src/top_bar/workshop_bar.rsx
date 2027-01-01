[logic]
use telar::window::{self, toggle_maximize};
use telar::{ControlSize, Handler, JustifyContent, Rect, SizeDimension, on_cleanup};
use telar_components::metrics::{control_height, control_pad_x};
use telar_components::{
    ButtonProps, SidebarTriggerProps, WindowControlsProps, button, sidebar_trigger,
    window_controls,
};
use telar_devtools::WORKBENCH_GRID;

use crate::arrangement::FindPlacement;
use crate::environment_menu::{EnvironmentMenuProps, environment_menu};
use crate::keymap::Action;
use crate::state::WorkshopState;
use crate::strings::{self, FIND_IN, PREVIEW, PREVIEWS, WORKSHOP};
use crate::top_bar::find_field::{FindFieldProps, find_field};
use crate::top_bar::{FIND_WIDTH, Frame, GAP, HEIGHT};
use crate::view_tabs::{ViewTabsProps, view_tabs};

/// The bar over the workshop, which is also the title bar of a window the workshop frames itself: the sidebar's opener, the label and the preview settings at the start, the trigger of the command menu in the middle, and the view switch, then the window's own controls, at the end. Each control keeps every stroke started on it rather than letting it move the window.
///
/// The trigger is centered on the window rather than between its neighbors: the two ends split the rest of the bar evenly whatever each holds. A window too narrow for that sets it between the two groups instead, as far from one as from the other, rather than letting the group that needs more push it toward the other and leave a gap on one side only. One too narrow for the field at all has a button at the end in its place.
pub(crate) struct Props {
    pub state: WorkshopState,
    /// What the command menu's trigger calls the workshop; its own name without one.
    #[props(default)]
    pub project_name: Option<String>,
    pub frame: Frame,
}

let (state, project_name, frame) = (props.state, props.project_name, props.frame);
let project = move || {
    project_name
        .clone()
        .unwrap_or_else(|| strings::text(WORKSHOP))
};
let placement = FindPlacement::follow();
let (bar, start, end) = (
    signal(Rect::default()),
    signal(Rect::default()),
    signal(Rect::default()),
);
// Only while the wider of the two groups still fits in an even share of what the field leaves.
let centered = memo(move || {
    let room = bar.get().width - 2.0 * WORKBENCH_GRID;
    let widest = start.get().width.max(end.get().width);
    room >= 2.0 * (widest + GAP) + FIND_WIDTH
});
let share = move || if centered.get() { 1.0 } else { 0.0 };
let basis = move |shared: bool| match shared {
    true => SizeDimension::Px(0.0),
    false => SizeDimension::Auto,
};
let is_own = frame == Frame::Own;
if is_own {
    window::set_decorations(false);
    on_cleanup(|| window::set_decorations(true));
}

[view]
row align:center shrink:0 height:HEIGHT pad_x:WORKBENCH_GRID gap:GAP role:banner track_rect:bar moves_window:(is_own) on_double_press:(is_own.then(|| Handler::from(toggle_maximize)))
    row align:center justify:start grow:(share()) shrink:(share()) basis:(basis($centered))
        row align:center shrink:0 gap:GAP track_rect:start
            row align:center shrink:0 holds_stroke
                sidebar_trigger sidebar:(state.sidebar()) label:(strings::text(PREVIEWS)) command:Action::ToggleSidebar
            // As tall and as set in as a button's label, so it stands level with the controls beside it.
            row align:center shrink:0 height:(control_height(ControlSize::Regular)) pad_x:(control_pad_x(ControlSize::Regular))
                text "{strings::text(PREVIEW)}" shrink:0 font_weight:semibold text_wrap:nowrap
            row align:center shrink:0 holds_stroke
                environment_menu state:(state.clone())
    row align:center justify:center shrink:1 min_width:0 grow:(1.0 - share()) basis:(basis(!$centered))
        if $placement == FindPlacement::Field
            find_field project:(project())
    row align:center justify:end grow:(share()) shrink:(share()) basis:(basis($centered))
        row align:center shrink:0 gap:GAP track_rect:end
            if $placement == FindPlacement::Button
                row align:center shrink:0 holds_stroke
                    button icon:"lucide:search" label:(strings::text_with(FIND_IN, &project())) variant:ghost tone:ink command:Action::Find
            row align:center shrink:0 holds_stroke
                view_tabs state:(state.clone())
            if is_own
                row align:center shrink:0 holds_stroke
                    window_controls
