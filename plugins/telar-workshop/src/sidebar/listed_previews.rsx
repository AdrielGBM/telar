[logic]
use std::rc::Rc;

use telar_devtools::{WORKBENCH_GRID, WORKBENCH_RADIUS, use_workbench_tokens};

use crate::sidebar::Panel;
use crate::sidebar::preview_rows::{PreviewRowsProps, preview_rows};
use crate::strings::{self, CLEAR_SEARCH, NO_MATCHES, NO_PREVIEWS};

/// The rows of the previews the sidebar lists, or that it has none to: with a way to clear the search where that is what left none.
pub(crate) struct Props {
    pub panel: Rc<Panel>,
}

let panel = props.panel;
panel.listing.answers_keyboard();
let (items, rows, search) = (panel.items, panel.rows, panel.state.search());
let has_previews = !panel.state.entries().is_empty();
let missing = if has_previews {
    NO_MATCHES
} else {
    NO_PREVIEWS
};
let is_empty = memo(move || items.with(Vec::is_empty));

[view]
col grow:1
    if $is_empty
        col align:start pad_x:(WORKBENCH_GRID * 2.0) gap:WORKBENCH_GRID
            text "{strings::text(missing)}" color:(use_workbench_tokens().text_muted)
            if has_previews
                row pad_x:WORKBENCH_GRID pad_y:(WORKBENCH_GRID / 2.0) radius:WORKBENCH_RADIUS role:button a11y_label:(strings::text(CLEAR_SEARCH)) on_press:(move |_| search.set(String::new()))
                    text "{strings::text(CLEAR_SEARCH)}" color:$theme.primary
    else
        preview_rows listing:(panel.listing.clone()) nodes:$items track_node_id:rows
