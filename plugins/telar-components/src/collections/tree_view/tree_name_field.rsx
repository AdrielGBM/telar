[logic]
use std::rc::Rc;

use crate::collections::tree_view::tree::{Row, Tree};
use crate::collections::tree_view::tree_names::called;
use crate::shared::name_field::{NameFieldProps, name_field};
use crate::shared::rows::RowKey;
use telar::{ReadSignal, focus};

/// The field the name of a row of a tree is edited in, which hands the keyboard back to the tree as the name is given or let go.
pub(crate) struct Props<K: RowKey> {
    /// The tree, whose nodes are named in their rows.
    pub tree: Tree<K>,
    /// The row.
    pub row: ReadSignal<Rc<Row<K>>>,
}

let (tree, shown) = (props.tree, props.row);
let naming = tree
    .names
    .expect("a field is opened only in a tree whose nodes are named")
    .naming;
let places = tree.state.places();
let label = Reactive::of(move || shown.with(|row| called(&row.node.label)));
let give = move || {
    let field = focus::current();
    if naming.enter() && focus::current() == field {
        tree.state.take_focus();
    }
};
let let_go = move || {
    naming.cancel();
    tree.state.take_focus();
};

[view]
name_field text:(naming.text()) label:label selected:(naming.selected()) refusal:(naming.refusal()) size:(places.size()) line:(places.line_height())
        on_enter:give on_cancel:let_go on_leave:(move || naming.leave())
