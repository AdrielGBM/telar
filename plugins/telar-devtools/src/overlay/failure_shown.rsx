[logic]
use super::Model;
use super::build::{errors, fold, hint, panel_kind, shown, text, title};
use crate::failure_panel::{FailurePanelProps, failure_panel};
use crate::workbench::WORKBENCH_GRID;

/// How wide the panel of a failure may get: a line of code and its message, not the whole window.
const PANEL_MAX_WIDTH: f32 = 640.0;

/// The panel of what failed, centered in the box it is placed as, following the failure as it changes while there is one whose panel is not folded away, and built again only when whether it may be folded changes. The box claims no pointer, so a press beside the panel is the app's.
pub(crate) struct Props {
    pub model: Model,
    /// Whether it stands in the room the inspector drawer leaves, which it does while the drawer is open, rather than over the whole app, which it does while the drawer is closed.
    pub beside_drawer: bool,
}

let model = props.model;
let beside_drawer = props.beside_drawer;
let kind =
    memo(move || panel_kind(model).filter(|_| beside_drawer || !model.inspector_open.get()));

[view]
col align:center justify:center pad:(WORKBENCH_GRID * 2.0) input_transparent
    match $kind as kind key *kind
        Some(foldable)
            let on_fold = fold(model, foldable.peek())
            failure_panel title:(shown(model, title)) detail:(shown(model, hint)) errors:(shown(model, errors)) text:(shown(model, text))
                    on_open_source:(|spot| { telar::open_source(&spot); }) on_fold:on_fold width:100% max_width:PANEL_MAX_WIDTH max_height:70%
        None
