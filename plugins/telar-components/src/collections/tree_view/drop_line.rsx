[logic]
use std::num::NonZeroU32;

use crate::collections::tree_view::tree::Tree;
use crate::shared;
use crate::shared::rows::RowKey;
use telar::DropPlace;

/// The rule drawn at the gap of a tree a payload would land in, set in to the level of the nodes it lands among.
pub(crate) struct Props<K: RowKey> {
    /// The tree.
    pub tree: Tree<K>,
}

let tree = props.tree;
let places = tree.state.places();
let gap = move || match tree.drag?.get().place()? {
    DropPlace::Between(index) => Some(index),
    DropPlace::Inside(_) => None,
};
let level = move || {
    gap()
        .and_then(|index| {
            tree.shown
                .with(|rows| rows.get(index).map(|row| row.position.level))
        })
        .unwrap_or(NonZeroU32::MIN)
};
let along = move || {
    let Some(index) = gap() else {
        return 0.0;
    };
    let count = tree.shown.with(|rows| rows.len());
    let top = match index.checked_sub(1) {
        Some(before) if index >= count => {
            let (top, height) = places.span(before);
            top + height
        }
        _ => places.span(index).0,
    };
    top - shared::focus_ring_width() / 2.0
};
let room = tree.room;

[view]
box absolute input_transparent inset_top:0 inset_start:($room.inset + $room.indent_of(level().get())) inset_end:$room.inset height:(shared::focus_ring_width())
        fill:(gap().map(|_| shared::accent())) translate_y:(along())
