[logic]
use telar_devtools::WORKBENCH_GRID;

use crate::empty_panel::{EmptyPanelProps, empty_panel};
use crate::panels::action_row::{ActionRowProps, action_row};
use crate::panels::actions::matching;
use crate::panels::actions_tools::{ActionsToolsProps, actions_tools};
use crate::state::WorkshopState;
use crate::strings::{self, ACTIONS, NO_ACTIONS, NO_ACTIONS_HINT, NO_MATCHING_ACTIONS};

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Nothing,
    NoMatches,
    Calls,
}

/// The calls the mounted preview's callbacks received, newest first, each with what it was called with, narrowed by a filter. The filter and the button that empties the log stand over the calls once there are any: in the panel rather than on the strip of tabs, where a field has no menu to fold into.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let (log, filter) = (props.state.actions(), props.state.actions_filter());
let listed = memo(move || matching(&log.calls(), &filter.get()));
let has_calls = memo(move || log.last().is_some());
let shown = memo(
    move || match (has_calls.get(), listed.with(Vec::is_empty)) {
        (false, _) => Shown::Nothing,
        (true, true) => Shown::NoMatches,
        (true, false) => Shown::Calls,
    },
);

[view]
col grow:1 min_width:0 min_height:0
    row shrink:0
        if $has_calls
            row grow:1 pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
                actions_tools filter:filter log:log
    col grow:1 min_width:0 min_height:0
        match $shown
            Shown::Nothing
                empty_panel title:NO_ACTIONS about:(Some(NO_ACTIONS_HINT)) grow:1 min_width:0 min_height:0
            Shown::NoMatches
                empty_panel title:NO_MATCHING_ACTIONS grow:1 min_width:0 min_height:0
            Shown::Calls
                scroll grow:1 a11y_label:(strings::text(ACTIONS))
                    col role:log a11y_label:(strings::text(ACTIONS))
                        for call in $listed key call.seq
                            action_row call:(call.peek())
