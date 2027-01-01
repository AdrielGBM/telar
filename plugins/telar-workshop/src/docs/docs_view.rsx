[logic]
use telar_devtools::use_workbench_tokens;

use crate::docs::entries_of;
use crate::docs::page::{PageProps, page};
use crate::state::WorkshopState;
use crate::strings::{self, NO_PREVIEWS};

/// What fills the canvas area while the workshop shows docs: the page of the selected preview's component, built afresh as another component is, which empties the action log as it opens.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let has_previews = !state.entries().is_empty();
let component = {
    let state = state.clone();
    memo(move || state.selected().map(|entry| (entry.package, entry.title)))
};

[view]
col grow:1 min_width:0 min_height:0
    if has_previews
        match component.get()
            Some((package, title))
                let entries = entries_of(&state, package, title)
                page state:(state.clone()) title:title entries:entries grow:1 min_width:0 min_height:0
            None
    else
        col grow:1 min_width:0 min_height:0 align:center justify:center role:status
            text "{strings::text(NO_PREVIEWS)}" color:(use_workbench_tokens().text_muted)
