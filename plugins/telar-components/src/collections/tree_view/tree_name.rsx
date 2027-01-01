[logic]
use std::rc::Rc;

use crate::collections::tree_view::tree::{Row, Tree};
use crate::collections::tree_view::tree_name_field::{TreeNameFieldProps, tree_name_field};
use crate::shared::rows::RowKey;
use telar::ReadSignal;

/// The label of a row of a tree, taking the room its row has and broken as the tree says, and the field in its place while its name is edited.
pub(crate) struct Props<K: RowKey> {
    /// The tree.
    pub tree: Tree<K>,
    /// The row.
    pub row: ReadSignal<Rc<Row<K>>>,
}

let (tree, shown) = (props.tree, props.row);
let id = shown.peek_with(|row| row.node.id.clone());
let editing = Reactive::of(move || tree.is_naming(&id));
let places = tree.state.places();

[view]
if tree.names.is_none()
    view label
else
    row grow:1 shrink:1 min_width:0
        if $editing
            tree_name_field tree:tree row:shown
        else
            view label

[view "label"]
text "{shown.with(|row| row.node.label.to_string())}" grow:1 shrink:1 min_width:0 text_wrap:(places.text_wrap()) max_lines:(places.max_lines()) ellipsis
