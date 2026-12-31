[logic]
use std::num::NonZeroU16;
use std::rc::Rc;

use crate::collections::tree_view::tree::{Row, Tree};
use crate::collections::tree_view::tree_name_field::{TreeNameFieldProps, tree_name_field};
use crate::shared::rows::RowKey;
use telar::{ReadSignal, TextWrap};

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
let wrap = tree.state.places().text_wrap();
let lines = (wrap == TextWrap::NoWrap).then_some(NonZeroU16::MIN);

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
text "{shown.with(|row| row.node.label.to_string())}" grow:1 shrink:1 min_width:0 text_wrap:(wrap) max_lines:(lines) ellipsis
