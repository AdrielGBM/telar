[logic]
use telar::{Announcement, Axis, NodeId};

use crate::collections::reorder_zones::insertion_line::{InsertionLineProps, insertion_line};
use crate::collections::reorder_zones::reorder_place::{ReorderPlaceProps, reorder_place};
use crate::collections::reorder_zones::reorder_zones::{Lane, ReorderGroup, ReorderItems};
use crate::shared;
use crate::shared::rows::RowKey;

/// One container of a [`ReorderGroup`], whose items are the rows of the loop its markup writes.
///
/// The container is announced as a list under its `label`, each item as a list item that takes focus and says where it stands. Written around a `virtual` loop inside a `scroll`, it builds only the items the scroll shows: every item is still a drop target and a stop for the keyboard's step, the unbuilt ones standing where the scroll places them, an item in hand stays in hand when it scrolls out of the built window, and Alt+↑ or Alt+↓ steps the focused item past the edge of the view, which follows it.
#[props(former(count = "write what it holds in a `for` with a `key`", item = "write what it holds in a `for` with a `key`", row = orientation))]
pub struct Props<P: Clone + 'static, K: RowKey> {
    /// The group the container belongs to, whose items are dragged within and between its containers.
    pub group: ReorderGroup<P>,
    /// This container's number in the group. The keyboard steps through containers in this order.
    #[props(default)]
    pub zone: usize,
    /// The items, written in a `for … key` loop: one per element of what the loop reads, built the first time its key is there and kept under it while it moves. A `virtual` loop, inside a `scroll`, builds only the items its scroll shows, and is then all the container holds.
    #[props(default)]
    pub children: ReorderItems<K>,
    /// What a reader calls the container. `None` (the default) leaves it to whatever is drawn beside it, such as a column's heading.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// The way the items run: one under the other (`vertical`, the default), as they always do around a `virtual` loop, whose rows run down its scroll, or side by side from the inline start (`horizontal`).
    #[props(default = Axis::Vertical)]
    pub orientation: Axis,
    /// The space between two items. A container of a `virtual` loop stacks its items as they come, so the space between them belongs inside what each row builds.
    #[props(default)]
    pub gap: f32,
    /// Whether the items run on into further lines once they reach the end of the container, `gap` apart both ways, rather than staying on one: a row of chips that wraps. An item is carried across the lines, and a drop lands on the line the pointer is on. A `virtual` loop keeps to one line.
    #[props(default)]
    pub wrap_items: bool,
    /// The smallest the container gets on both axes, so an empty one is still somewhere to drop.
    #[props(default = shared::MIN_TARGET)]
    pub min_extent: f32,
}

let (group, zone) = (props.group, props.zone);
let lane = Lane::of(&props.children, zone, props.orientation, props.wrap_items)?;
let axis = lane.axis;
let gap = lane.gap(props.gap);
let label = props.label;
let laid = {
    let (group, lane) = (group.clone(), lane.clone());
    memo(move || group.laid_out(&lane))
};
let said: RwSignal<Announcement> = signal(Announcement::default());
let held: RwSignal<Option<NodeId>> = signal(None);
{
    let (group, lane) = (group.clone(), lane.clone());
    effect(move || {
        if let Some(held) = held.get() {
            untrack(|| group.register(&lane, held, said));
        }
    });
}

[view]
col
    col role:list a11y_label:(label.map(|label| label.get())) track_node_id:held min_width:(props.min_extent) min_height:(props.min_extent)
        if let Some(window) = lane.window.clone()
            for place in $laid key place.clone() virtual over:(window.rows.rekeyed()) overscan:(window.overscan)
                reorder_place group:(group.clone()) lane:(lane.clone()) laid:(place.peek())
        else
            box axis:(axis) gap:(gap) wrap:(props.wrap_items)
                for place in $laid key place.clone()
                    reorder_place group:(group.clone()) lane:(lane.clone()) laid:(place.peek())
        insertion_line group:(group.clone()) zone:zone gap:gap
    box role:status absolute:fill input_transparent announces:$said
