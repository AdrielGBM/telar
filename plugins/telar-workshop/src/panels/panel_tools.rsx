[logic]
use std::collections::HashMap;

use telar::{Rect, RwSignal};
use telar_components::{ButtonProps, button};
use telar_devtools::{InspectionTogglesProps, inspection_toggles};

use crate::interactions::play_tools::{PlayToolsProps, play_tools};
use crate::panels::edited_args;
use crate::state::{PanelTab, WorkshopState};
use crate::strings::{self, RESET_ALL};

/// What acts on one panel, in place on the strip of tabs: putting every arg edited back to its default, the play's tools, or the marks over the canvas. The actions' stand in their panel instead, where its filter has room.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub tab: PanelTab,
    /// Takes how wide the tools stand, under the panel they act on.
    pub widths: RwSignal<HashMap<PanelTab, f32>>,
}

let (state, tab, widths) = (props.state, props.tab, props.widths);
let laid = signal(Rect::default());
effect(move || {
    let width = laid.get().width;
    if widths.with(|widths| widths.get(&tab) != Some(&width)) {
        widths.update(|widths| {
            widths.insert(tab, width);
        });
    }
});
let edited = {
    let state = state.clone();
    move || edited_args(&state)
};

[view]
row shrink:0 track_rect:laid
    match tab
        PanelTab::Controls
            row
                if let Some(args) = edited()
                    button label:(strings::text(RESET_ALL)) variant:ghost tone:ink on_press:(move |_| args.reset())
        PanelTab::Interactions
            play_tools state:state
        PanelTab::Layout
            inspection_toggles inspection:(state.inspection())
        PanelTab::Actions | PanelTab::Accessibility | PanelTab::State | PanelTab::Snapshot
