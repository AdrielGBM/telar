[logic]
use telar_components::{ButtonProps, ItemProps, ItemToggle, MenuProps, button, item, menu};

use crate::interactions::replay;
use crate::panels::edited_args;
use crate::state::{PanelTab, WorkshopState};
use crate::strings::{
    self, BACK_TO_LIVE, MEASURE, MORE_PANEL_TOOLS, OUTLINE, REPLAY, RESET_ALL, RUN_ON_MOUNT,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PlayTool {
    BackToLive,
    Replay,
}

/// What acts on one panel, folded behind one menu where the strip of tabs has no room for it; nothing for a panel with no tools on the strip.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub tab: PanelTab,
}

let (state, tab) = (props.state, props.tab);
let interactions = state.interactions().clone();
let inspection = state.inspection();
let (edited, resetting) = (state.clone(), state.clone());
let has_edited = move || edited_args(&edited).is_some();
let reset = move || {
    if let Some(args) = edited_args(&resetting) {
        args.reset();
    }
};
let act = {
    let interactions = interactions.clone();
    move |tool: PlayTool| match tool {
        PlayTool::BackToLive => interactions.back_to_live(),
        PlayTool::Replay => replay(&state),
    }
};

[view]
row
    match tab
        PanelTab::Controls
            menu
                view opener
                item label:(strings::text(RESET_ALL)) disabled:(!has_edited()) on_press:(move |_| reset())
        PanelTab::Interactions
            menu on_activate:act
                view opener
                if interactions.picked().is_some()
                    item key:PlayTool::BackToLive label:(strings::text(BACK_TO_LIVE))
                item label:(strings::text(RUN_ON_MOUNT)) toggle:ItemToggle::Switch selected:(interactions.auto_run())
                item key:PlayTool::Replay label:(strings::text(REPLAY))
        PanelTab::Layout
            menu
                view opener
                item label:(strings::text(OUTLINE)) toggle:ItemToggle::Switch selected:(inspection.outline())
                item label:(strings::text(MEASURE)) toggle:ItemToggle::Switch selected:(inspection.measure())
        PanelTab::Actions | PanelTab::Accessibility | PanelTab::State | PanelTab::Snapshot

[view "opener"]
button slot:"trigger" icon:"lucide:ellipsis" label:(strings::text(MORE_PANEL_TOOLS)) variant:ghost tone:ink
