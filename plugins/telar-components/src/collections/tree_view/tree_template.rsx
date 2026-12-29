[logic]
use std::cell::RefCell;
use std::rc::Rc;

use crate::collections::tree_view::tree::{Handed, Row, Tree};
use crate::collections::tree_view::tree_name::{TreeNameProps, tree_name};
use crate::collections::tree_view::tree_name_field::{TreeNameFieldProps, tree_name_field};
use crate::collections::tree_view::tree_names::TreeLabelContext;
use crate::shared::rows::RowKey;
use telar::ReadSignal;

/// What a tree's template builds of a row's node, built again as the node says something else, but not under the name being edited in it, and in its place, where the template draws no [`tree_label`](crate::tree_label), the field the name is edited in.
pub(crate) struct Props<K: RowKey> {
    /// The tree.
    pub tree: Tree<K>,
    /// The row.
    pub row: ReadSignal<Rc<Row<K>>>,
    /// Whether the node's name is being edited.
    pub naming: Reactive<bool>,
}

let (tree, shown, naming) = (props.tree, props.row, props.naming);
let room = tree.room;
let label_drawn = signal(false);
let gives_way = Reactive::of(move || naming.get() && !label_drawn.get());
let named = TreeLabelContext(Children::one(move || {
    label_drawn.set_if_changed(true);
    tree_name(TreeNameProps::props().tree(tree).row(shown).build())
}));
let drawn = {
    let before = RefCell::new(None);
    memo(move || {
        let kept = before.take().filter(|_| naming.get());
        let node = kept.unwrap_or_else(|| shown.with(|row| Handed(row.node.clone())));
        before.replace(Some(node.clone()));
        node
    })
};

[view]
row align:center gap:($room.gap) grow:1 shrink:1 min_width:0
    row grow:1 shrink:1 min_width:0 shown:(!$gives_way)
        match $drawn as handed key handed.clone()
            handed
                row align:center gap:($room.gap) grow:1 shrink:1 min_width:0
                    children tree.template with:(handed.peek().0) member_of:(named.clone())
    if tree.names.is_some()
        row grow:1 shrink:1 min_width:0 shown:$gives_way
            if $gives_way
                tree_name_field tree:tree row:shown
