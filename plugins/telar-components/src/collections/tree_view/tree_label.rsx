[logic]
use crate::collections::tree_view::tree_names::TreeLabelContext;
use telar::{LayoutError, use_membership};

/// The label of the node that a [`tree_view`](crate::tree_view)'s `row` slot draws, on one line cut short with an ellipsis where its room ends, or on more in a tree that wraps, and in its place the field the node's name is edited in with [`TreeNames`](crate::TreeNames). A `row` drawn without one gives the whole of what it draws up to that field. Refused outside a tree's `row`.
pub struct Props {}

let TreeLabelContext(label) = use_membership::<TreeLabelContext>().ok_or_else(|| {
    LayoutError::Engine(
        "a `tree_label` draws the label of the node a `tree_view` draws a row of: write it in the tree's `row` slot".to_string(),
    )
})?;

[view]
row grow:1 shrink:1 min_width:0
    children label
