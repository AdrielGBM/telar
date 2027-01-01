[logic]
use crate::canvas::no_previews::{NoPreviewsProps, no_previews};
use crate::matrix::matrix_page::{MatrixPageProps, matrix_page};
use crate::state::WorkshopState;

/// What fills the canvas area while the workshop shows a matrix: the page of the selected preview, built afresh as another is.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let is_empty = state.entries().is_empty();
let selected = {
    let state = state.clone();
    memo(move || state.selected())
};

[view]
col grow:1 min_width:0 min_height:0
    if is_empty
        no_previews
    else
        match $selected as selected key selected.map(|entry| entry.id)
            Some(entry)
                matrix_page state:(state.clone()) entry:(entry.peek()) grow:1 min_width:0 min_height:0
            None
