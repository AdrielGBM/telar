[logic]
use telar::focus::FocusId;
use telar::{Key, NodeId, Rect};

use crate::collections::list::item::ListTokens;
use crate::collections::reorder_zones::reorder_zones::{Held, Lane, ReorderGroup};
use crate::shared;
use crate::shared::drag_label::{DragLabelProps, drag_label};
use crate::shared::rows::RowKey;

/// An item of a container of a [`ReorderGroup`]: what its row builds, in a list item the pointer picks up, the keyboard steps and a drop onto it frames, padded as a list's row and as tall as the container's rows, or at least as tall as a list's row where they have no one height.
pub(crate) struct Props<P: Clone + 'static, K: RowKey> {
    /// The group.
    pub group: ReorderGroup<P>,
    /// The container it stands in.
    pub lane: Lane<K>,
    /// Its key.
    pub id: K,
}

let (lane, id) = (props.lane, props.id);
let content = lane.content(&id)?;
let node: RwSignal<Option<NodeId>> = signal(None);
let control: RwSignal<Option<FocusId>> = signal(None);
let item = Held::new(props.group, &lane, id.clone(), node);
effect({
    let (item, lane) = (item.clone(), lane.clone());
    move || {
        if let Some(node) = node.get() {
            item.join(&lane, &id, node, control.get());
        }
    }
});
let size = item.size();
let row = lane.height();
let laid: RwSignal<Rect> = signal(Rect::default());
let carried = {
    let item = item.clone();
    move || item.carried()
};
let place = {
    let item = item.clone();
    move || lane.is_windowed().then(|| lane.position(item.slot().index))
};
let frame = {
    let item = item.clone();
    Handler::from(move |style: RectStyle, _: Rect| item.framed(style))
};
let activate = item.activation();
let named = item.is_named();

[view]
row role:listitem track_node_id:node track_focus_id:control track_rect:laid positioned:(place()) drag_item:(carried())
        consumes_keys:(item.keys()) on_key:(move |key: &Key| item.step_key(key)) on_press:activate
        align:center shrink:(row.map(|_| 0.0)) pad_x:(ListTokens::current().pad_x(size))
        min_height:(row.is_none().then(|| ListTokens::current().row_height(size)))
        absolute:(item.lifted().is_some()) width:(item.lifted().map(|(width, _)| width)) height:(item.lifted().map(|(_, height)| height).or(row))
        translate_x:(item.travel($laid).0) translate_y:(item.travel($laid).1)
        radius:(ListTokens::current().radius()) hover_style(fill:(shared::hover_wash())) surface:(Some(frame))
    children content
    if named
        drag_label label:(Reactive::of({ let item = item.clone(); move || item.label() })) pointer:(Reactive::of({ let item = item.clone(); move || item.pointer() }))
