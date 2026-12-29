[logic]
use std::rc::Rc;

use crate::collections::tree_view::tree::{Handed, Row, Tree};
use crate::shared::row_cells::action_cells;
use crate::shared::rows::RowKey;
use telar::{AlignItems, LayoutStyle, ReadSignal};

/// The cells at the end of a row of a tree grid, one for each control the tree's action builds of its node, built again as the node says something else.
pub(crate) struct Props<K: RowKey> {
    /// The tree.
    pub tree: Tree<K>,
    /// The row.
    pub row: ReadSignal<Rc<Row<K>>>,
}

let (tree, shown) = (props.tree, props.row);
let room = tree.room;
let said = Reactive::of(move || shown.with(|row| Handed(row.node.clone())));
let actions = move |Handed(node): Handed<K>| {
    let beside = move || {
        LayoutStyle::row()
            .align(AlignItems::STRETCH)
            .shrink(0.0)
            .gap(room.get().gap)
            .pad_start(room.get().gap)
            .pad_end(room.get().pad_x)
    };
    Children::one(move || {
        action_cells(tree, &node.id, beside, |part| {
            tree.action.build_with_membership(node.clone(), part)
        })
    })
};

[view]
row align:stretch shrink:0
    match $said as handed key handed.clone()
        handed
            let cells = actions(handed.peek())
            children cells
