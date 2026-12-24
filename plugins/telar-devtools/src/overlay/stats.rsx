[logic]
use super::Model;
use super::cluster::{ClusterProps, cluster};

/// The stats over the whole of the box they are declared in, standing in the corner of it the person chose: in a corner of the app's window while the inspector is closed, and in the room the drawer leaves while it is open, so neither covers the other.
pub(crate) struct Props {
    pub model: Model,
    /// Whether these are the stats beside the drawer, rather than those over the window.
    pub beside_drawer: bool,
}

let model = props.model;
let beside_drawer = props.beside_drawer;
let room: RwSignal<Option<NodeId>> = signal(None);

[view]
col absolute:fill input_transparent track_node_id:room
    if model.inspector_open.get() == beside_drawer
        cluster model:model room:room
