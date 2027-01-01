[logic]
use telar::preview::host::Args;

use crate::empty_panel::{EmptyPanelProps, empty_panel};
use crate::empty_state::{Example, Snippet};
use crate::panels::arg_table::{ArgTableProps, arg_table};
use crate::state::WorkshopState;
use crate::strings::{self, CONTROLS, NO_ARGS, NO_ARGS_HINT, NOTHING_SELECTED};

const EXAMPLES: &[Example] = &[
    Example {
        language: Snippet::Rust,
        code: ".label(p.arg(\"label\", \"Save\"))",
    },
    Example {
        language: Snippet::Rsx,
        code: "[preview \"Default\"]\nbutton label:\"Save\"",
    },
];

/// The selected preview's args to read and edit, or why there are none.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let selected = {
    let state = state.clone();
    memo(move || state.selected())
};

[view]
col grow:1 min_width:0 min_height:0
    match selected.get()
        Some(entry)
            view listed with:(state.args(&entry))
        None
            empty_panel title:NOTHING_SELECTED grow:1 min_width:0 min_height:0

[view "listed" with:(args: Args)]
let has_args = memo({ let args = args.clone(); move || !args.states().is_empty() })
col grow:1 min_width:0 min_height:0
    if $has_args
        scroll grow:1 a11y_label:(strings::text(CONTROLS))
            arg_table args:args
    else
        empty_panel title:NO_ARGS about:(Some(NO_ARGS_HINT)) examples:EXAMPLES grow:1 min_width:0 min_height:0
