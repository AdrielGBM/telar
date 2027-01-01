[logic]
use telar::{ControlSize, Rect, signal};
use telar_components::{ButtonProps, TabProps, TabsAppearance, TabsProps, button, tab, tabs};
use telar_devtools::{
    AccessibilityPanelProps, InspectorPanelProps, StatePanelProps, WORKBENCH_GRID,
    accessibility_panel, inspector_panel, state_panel,
};

use crate::interactions::play_panel::{PlayPanelProps, play_panel};
use crate::panels::actions_panel::{ActionsPanelProps, actions_panel};
use crate::panels::controls_panel::{ControlsPanelProps, controls_panel};
use crate::panels::folded_tools::{FoldedToolsProps, folded_tools};
use crate::panels::panel_tools::{PanelToolsProps, panel_tools};
use crate::panels::tab_badge::{TabBadgeProps, tab_badge};
use crate::panels::{
    HEADER_HEIGHT, Room, count, counts, subtle_rule, tab_key, tone, unfold_on_a_tab,
};
use crate::snapshot::snapshot_panel::{SnapshotPanelProps, snapshot_panel};
use crate::state::{PanelPosition, PanelTab, WorkshopState};
use crate::strings::{self, FOLD_PANELS, HIDE_PANELS, PANELS, UNFOLD_PANELS};

const TABS: [PanelTab; 7] = [
    PanelTab::Controls,
    PanelTab::Actions,
    PanelTab::Interactions,
    PanelTab::Layout,
    PanelTab::Accessibility,
    PanelTab::State,
    PanelTab::Snapshot,
];

/// The panels along the canvas: a strip of tabs, each with what its panel counts after its name, over the panel chosen. At the end of the strip stand the tools of that panel, in place or folded into a menu where the tabs leave them no room, and the button that folds the panels down to the strip.
///
/// With the panels on the right, where a strip of tabs has no room to stand on its own, the button hides them instead. Choosing a tab, the one already chosen included, unfolds them: it is asking to see it.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let (shown, collapsed, position) = (
    state.panel_tab(),
    state.panel_collapsed(),
    state.panel_position(),
);
let room = Room::new();
let folded = room.folded(shown);
let spare = signal(Rect::default());
effect(move || {
    room.spare.set_if_changed(spare.get().width);
});
unfold_on_a_tab(&state);
let fold = move || collapsed.update(|folded| *folded = !*folded);

[view]
tabs value:shown label:(strings::text(PANELS)) appearance:(TabsAppearance::Line) style:subtle_rule grow:1 min_width:0 min_height:0
    // Level with the tabs, which a line bar stands on its rule.
    row slot:"trailing" align:end grow:1 min_height:HEADER_HEIGHT gap:WORKBENCH_GRID pad_end:WORKBENCH_GRID
        box grow:1 min_width:0 track_rect:spare
        row align:center shrink:0
            match ($shown, $folded) as at key *at
                (shown, true)
                    folded_tools state:(state.clone()) tab:(shown.peek())
                (shown, false)
                    panel_tools state:(state.clone()) tab:(shown.peek()) widths:room.tools
        row shrink:0
            match ($position, $collapsed)
                (PanelPosition::Right, _)
                    button icon:"lucide:chevron-right" label:(strings::text(HIDE_PANELS)) variant:ghost tone:ink on_press:(move |_| fold())
                (PanelPosition::Bottom, false)
                    button icon:"lucide:chevron-down" label:(strings::text(FOLD_PANELS)) variant:ghost tone:ink on_press:(move |_| fold())
                (PanelPosition::Bottom, true)
                    button icon:"lucide:chevron-up" label:(strings::text(UNFOLD_PANELS)) variant:ghost tone:ink on_press:(move |_| fold())
    for of in TABS
        if counts(of)
            tab value:of label:(strings::text(tab_key(of)))
                tab_badge slot:"trailing" count:(count(&state, of)) tone:(tone(&state, of))
                view panel with:of
        else
            tab value:of label:(strings::text(tab_key(of)))
                view panel with:of

[view "panel" with:(of: PanelTab)]
col grow:1 min_width:0 min_height:0
    match of
        PanelTab::Controls
            controls_panel state:(state.clone()) grow:1 min_width:0 min_height:0
        PanelTab::Actions
            actions_panel state:(state.clone()) grow:1 min_width:0 min_height:0
        PanelTab::Interactions
            play_panel state:(state.clone()) grow:1 min_width:0 min_height:0
        PanelTab::Layout
            inspector_panel inspection:(state.inspection())
        PanelTab::Accessibility
            accessibility_panel inspection:(state.inspection())
        PanelTab::State
            state_panel panels:(state.panels())
        PanelTab::Snapshot
            snapshot_panel state:(state.clone()) grow:1 min_width:0 min_height:0
