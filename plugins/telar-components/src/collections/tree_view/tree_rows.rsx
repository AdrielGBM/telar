[logic]
use crate::collections::rows_handle::RowsHandle;
use crate::collections::tree_view::drop_line::{DropLineProps, drop_line};
use crate::collections::tree_view::tree::{Reach, Tree, follow_names};
use crate::collections::tree_view::tree_item::{TreeItemProps, tree_item};
use crate::shared::drag_label::{DragLabelProps, drag_label};
use crate::shared::rows::RowKey;
use telar::NodeId;

/// The rows of a tree, windowed in the scroll they are built in: only those on screen, and the cursor's wherever the view is, and over them the line where a payload carried over the tree would land.
pub(crate) struct Props<K: RowKey> {
    /// The tree.
    pub tree: Tree<K>,
    /// What a node is found in.
    pub reach: Reach<K>,
    /// What the application brings a node into view with.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
}

let (tree, reach) = (props.tree, props.reach);
let places = tree.state.places();
let room = tree.room;
places.led_by(props.handle, move |id| reach.sought(id));
if let Some(names) = tree.names {
    follow_names(tree, names, reach);
}
let laid: RwSignal<Option<NodeId>> = signal(None);
if let Some(drag) = tree.drag {
    effect(move || {
        if let Some(laid) = laid.get() {
            drag.get().register(laid);
        }
    });
}
let listed = Reactive::of(move || tree.shown.with(|rows| rows.to_vec()));

[view]
col pad_x:$room.inset track_text:(tree.around)
    col track_node_id:laid
        for row in $listed key row.node.id.clone() virtual over:(places.keyed()) overscan:(places.overscan()) keep:(tree.cursor_row()) motion:(places.runs())
            match tree.shape_of(&$row) as shape key *shape
                _
                    tree_item tree:tree row:row
    if let Some(drag) = tree.drag
        drop_line tree:tree
        drag_label label:(Reactive::of(move || drag.get().label())) pointer:(Reactive::of(move || drag.get().pointer()))
