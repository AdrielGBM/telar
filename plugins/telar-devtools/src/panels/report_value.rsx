[logic]
use std::collections::HashSet;
use std::sync::Arc;

use telar::ControlSize;
use telar_components::{TreeNode, TreeViewProps, TreeViewTokens, tree_view};

const SIZE: ControlSize = ControlSize::Small;
const MOST_ROWS: usize = 10;

/// A value folded into its parts, its outermost ones open.
pub(crate) struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    pub items: Memo<Vec<TreeNode<Arc<str>>>>,
}

let items = props.items;
let expanded = signal(HashSet::from_iter(
    items.peek().iter().map(|root| root.id.clone()),
));
let shown = memo(move || items.with(|items| expanded.with(|open| rows(items, open))));

fn rows(nodes: &[TreeNode<Arc<str>>], open: &HashSet<Arc<str>>) -> usize {
    let under = |node: &TreeNode<Arc<str>>| match open.contains(&node.id) {
        true => rows(node.child_nodes(), open),
        false => 0,
    };
    nodes.iter().map(|node| 1 + under(node)).sum()
}

[view]
col min_width:0 height:(TreeViewTokens::current().row_height(SIZE) * $shown.min(MOST_ROWS) as f32)
    tree_view items:items expanded:expanded label:$props.label size:SIZE wrap:true
