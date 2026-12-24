[logic]
use telar::RwSignal;
use telar::preview::ActionLog;
use telar_components::{ButtonProps, TextInputProps, button, text_input};
use telar_devtools::WORKBENCH_GRID;

use crate::strings::{self, CLEAR_ACTIONS, FILTER_ACTIONS};

/// The filter field and the button that empties the log, for the end of the strip while the actions panel is shown.
pub struct Props {
    pub filter: RwSignal<String>,
    pub log: ActionLog,
}

let log = props.log;

[view]
row align:center gap:WORKBENCH_GRID
    text_input label:(strings::reactive(FILTER_ACTIONS)) label_hidden value:(props.filter) placeholder:(strings::reactive(FILTER_ACTIONS)) width:200
    button label:(strings::reactive(CLEAR_ACTIONS)) variant:ghost tone:ink on_press:(move |_| log.clear())
