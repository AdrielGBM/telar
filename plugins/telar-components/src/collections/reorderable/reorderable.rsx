[logic]
use telar::{Axis, ControlSize, DragSession, DropPlace, Handler};

use crate::collections::reorder_zones::reorder_zone::{ReorderZoneProps, reorder_zone};
use crate::collections::reorder_zones::reorder_zones::{
    DropPreview, DropReach, ReorderGroup, ReorderItems, ZonePlace,
};
use crate::shared::rows::RowKey;

/// A list whose items are reordered in place: a [`ReorderGroup`] of one container in a session of its own, whose moves are reported as positions in that container.
///
/// The widget owns the *interaction* and nothing else: the items, their identity and what happens to them stay with the caller — [`on_move`](Self::on_move) is called with the two positions and writes nothing itself.
///
/// The list is announced as a list under its [`label`](Self::label) and each item as a list item that takes focus. An item is dragged along the list's axis, or across its lines when it wraps, never past its ends, and Escape mid-drag puts it back. From the keyboard, Alt with an arrow along the list moves the focused item one place earlier or later (Alt+← and Alt+→ in a row, mirrored right to left; Alt+↑ and Alt+↓ in a column), and Alt+Home and Alt+End to the first or last place. Each step tells a reader the place the item lands in, and a step at an end of the list, with nowhere to go, the place it still stands in.
#[props(former(count = "write what it holds in a `for` with a `key`", item = "write what it holds in a `for` with a `key`", row = orientation))]
pub struct Props<K: RowKey> {
    /// What the list holds, the name a reader hears it by: "Tabs", "Playlist".
    #[props(into)]
    pub label: Reactive<String>,
    /// The items, written in a `for … key` loop: one per element of what the loop reads, built the first time its key is there and kept under it while it moves.
    #[props(default)]
    pub children: ReorderItems<K>,
    /// The drop landed: move the item stored at `from` into slot `to`, counting slots in the list *before* the move. [`telar::apply_move`] is that rule over a `Vec`, if the caller's storage is one.
    #[props(some, default)]
    pub on_move: Option<Handler<fn(usize, usize)>>,
    /// The way the items run: one under the other (`vertical`, the default), or side by side from the inline start (`horizontal`).
    #[props(default = Axis::Vertical)]
    pub orientation: Axis,
    /// The space between the items. `0` by default.
    #[props(default)]
    pub gap: f32,
    /// Whether the items run on into further lines once they reach the end of the list, `gap` apart both ways, rather than staying on one. An item is then carried across the lines, and lands on the line the pointer is on.
    #[props(default)]
    pub wrap_items: bool,
    /// How far the pointer must travel before a press counts as a drag rather than a click on the item. [`telar::DRAG_THRESHOLD`] by default, as every drag a person starts.
    #[props(default = telar::DRAG_THRESHOLD)]
    pub drag_threshold: f32,
    /// How large the items are drawn: their padding and their least height, as a list's rows of that size.
    #[props(default)]
    pub size: ControlSize,
    /// How the slot the item in hand would land in is shown.
    #[props(default = DropPreview::Gap)]
    pub drop_preview: DropPreview,
}

let on_move = props.on_move;
let group = ReorderGroup::new(&DragSession::new(), Some)
    .reach(DropReach::OwnZone)
    .drop_preview(props.drop_preview)
    .size(props.size)
    .drag_threshold(props.drag_threshold)
    .on_drop(move |from: ZonePlace, to| {
        if let (DropPlace::Between(to), Some(on_move)) = (to, on_move) {
            on_move.run(from.index, to.index);
        }
    });

[view]
reorder_zone group:group children:props.children label:$props.label orientation:props.orientation gap:props.gap wrap_items:props.wrap_items
