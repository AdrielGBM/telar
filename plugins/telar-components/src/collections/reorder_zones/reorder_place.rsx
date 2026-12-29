[logic]
use crate::collections::reorder_zones::reorder_item::{ReorderItemProps, reorder_item};
use crate::collections::reorder_zones::reorder_zones::{Laid, Lane, ReorderGroup};
use crate::shared::rows::RowKey;

/// What a container of a [`ReorderGroup`] lays out at one place: an item, or the room the item lifted out of the containers would land in, an empty box of its size.
pub(crate) struct Props<P: Clone + 'static, K: RowKey> {
    /// The group.
    pub group: ReorderGroup<P>,
    /// The container.
    pub lane: Lane<K>,
    /// What stands there.
    pub laid: Laid<K>,
}

let (group, lane, laid) = (props.group, props.lane, props.laid);
let (width, height) = group.lifted_size();
let height = lane.height().unwrap_or(height);

[view]
if let Laid::Item(id) = laid
    reorder_item group:(group.clone()) lane:(lane.clone()) id:id
else
    box width:(width) height:(height)
