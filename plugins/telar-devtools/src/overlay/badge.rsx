[logic]
use std::rc::Rc;

use telar::{Key, Tone};
use telar_components::{TagProps, tag};

use super::place::Place;
use super::{Model, fps_label};
use crate::strings::{self, DEV, TOGGLE_PANEL};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens};

/// The FPS badge: the frame rate beside a tag saying the app runs in development. A press opens the panel; a drag, or Alt and an arrow while it has focus, takes it to another corner.
pub(crate) struct Props {
    pub model: Model,
    pub place: Rc<Place>,
    /// Where the badge's node is written once it is built.
    pub node: RwSignal<Option<NodeId>>,
}

let model = props.model;
let place = props.place;
let node = props.node;

[style]
use crate::styles::{card, mono};

[view]
row @card track_node_id:node align:center gap:(WORKBENCH_GRID * 0.75) pad_y:(WORKBENCH_GRID / 2.0) pad_x:(WORKBENCH_GRID * 0.75)
        fill:(use_workbench_tokens().panel_background) hover_style(fill:$theme.surface_alt) input_opaque role:button
        toggled:(model.panel_open.get()) a11y_label:(strings::text(TOGGLE_PANEL)) described:(Some(place.description()))
        on_press:(move |_| model.panel_open.toggle()) drag_threshold:DRAG_THRESHOLD on_drag:(move |_, _| place.drag())
        on_drag_end:(move |_, _| place.let_go()) on_drag_cancel:(move || place.give_up()) consumes_keys:(Place::kept_keys()) on_key:(move |key: &Key| place.key(key))
    tag label:(strings::text(DEV)) tone:success
    text @mono "{fps_label(model)}" font_weight:semibold
