[logic]
use std::rc::Rc;

use telar::{CommandScope, ControlSize, Rect, RectStyle, commands};
use telar_components::{SidebarProps, WindowEdgesProps, metrics, sidebar, window_edges};
use telar_devtools::{use_workbench_tokens, workbench_card};

use crate::keymap::help::{HelpProps, help};
use crate::keymap::workshop_commands::{WorkshopCommandsProps, workshop_commands};
use crate::keymap::{Action, Keymap};
use crate::panels::panel_tabs::{PanelTabsProps, panel_tabs};
use crate::shown_view::{ShownViewProps, shown_view};
use crate::sidebar::Panel;
use crate::sidebar::preview_list::{PreviewListProps, preview_list};
use crate::sidebar::preview_search::{PreviewSearchProps, preview_search};
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{self, PANELS, PREVIEWS, RESIZE_SIDEBAR, WORKSPACE};
use crate::top_bar::Frame;
use crate::top_bar::workshop_bar::{WorkshopBarProps, workshop_bar};
use crate::view_switch::view_key;
use crate::workshop_area::{WorkshopAreaProps, workshop_area};
use crate::workspace::{WorkspaceProps, workspace};

/// The workshop's layout: the top bar over the sidebar, and the canvas area beside it — the canvas or the docs page, as the view says — with the panels along one of its edges, each pane resized by a splitter. A window the workshop frames itself has its borders to resize it by, over everything else.
///
/// The shell owns where each region sits, how big it is and what it is announced as, and how that changes with the window's width: a narrow window shows the sidebar in a drawer and the panels below the canvas. What a region shows is its own module's. The workspace — the canvas area and the panels, each a region of it — is the main landmark and holds the splitter between the two; the sidebar's is inside the sidebar's own, so a reader finds nothing between the landmarks.
pub(crate) struct Props {
    pub state: WorkshopState,
    /// The name the top bar shows; the workshop's own without one.
    #[props(default)]
    pub project_name: Option<String>,
    pub frame: Frame,
}

let (state, project_name, frame) = (props.state, props.project_name, props.frame);
let keymap = Keymap::new(&state);
let table = {
    let keymap = keymap.clone();
    commands(CommandScope::Surface, move |action: Action| {
        keymap.run(action)
    })
};
let panel = Rc::new(Panel::new(&state));
panel.reveal_matches();
let gap = metrics::gap_sm(ControlSize::Regular);
let view = state.view();
let backdrop = move || {
    let tokens = use_workbench_tokens();
    match view.get() {
        ViewMode::Docs => tokens.panel_background,
        _ => tokens.canvas_backdrop,
    }
};
let sidebar_style = |_: RectStyle, _: Rect| {
    workbench_card().with_fill(use_workbench_tokens().sidebar_background)
};

[view]
col width:100% height:100% fill:(use_workbench_tokens().backdrop) commands:table
    workshop_bar state:(state.clone()) project_name:project_name frame:frame
    col grow:1 min_width:0 min_height:0 pad_x:gap pad_bottom:gap
        sidebar label:(strings::text(PREVIEWS)) context:(state.sidebar()) open:(state.sidebar_open()) panel_width:(state.sidebar_width()) shortcut:None rail_label:(strings::text(RESIZE_SIDEBAR)) page_label:(strings::text(WORKSPACE)) style:sidebar_style
            preview_search slot:"header" panel:(panel.clone())
            preview_list panel:(panel.clone())
            workspace slot:"page" state:(state.clone()) gap:gap
                workshop_area slot:"canvas" name:(strings::text(view_key($view))) fill:(backdrop()) grow:1 min_width:0 min_height:0
                    shown_view state:(state.clone()) grow:1 min_width:0 min_height:0
                workshop_area slot:"panels" name:(strings::text(PANELS)) fill:(use_workbench_tokens().panel_background) grow:1 min_width:0 min_height:0
                    panel_tabs state:(state.clone())
    workshop_commands state:(state.clone()) open:keymap.commands
    help open:keymap.shortcuts
    if frame == Frame::Own
        window_edges
