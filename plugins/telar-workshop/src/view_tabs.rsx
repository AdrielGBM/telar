[logic]
use telar_components::{TabProps, TabsProps, tab, tabs};

use crate::state::WorkshopState;
use crate::strings::{self, VIEW};
use crate::view_switch::{VIEWS, shown_by, view_icon};

/// The view switch in the top bar: icon tabs choosing what the area beside the sidebar shows, each named by a tooltip with the shortcut that picks it.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let view = props.state.view();

[view]
tabs value:view label:(strings::text(VIEW))
    for (view, key) in VIEWS
        tab value:view label:(strings::text(&key)) icon:(view_icon(view)) command:(shown_by(view))
