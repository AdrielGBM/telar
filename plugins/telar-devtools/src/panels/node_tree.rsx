[logic]
use std::collections::HashSet;
use std::sync::Arc;

use telar_components::{
    ContextMenuProps, ItemProps, Selection, SeparatorProps, TreeNode, TreeViewProps,
    context_menu, item, separator, tree_view,
};

use super::tree_menu::TreeMenu;
use crate::strings;

/// A tree of rows, one of them chosen at a time, under the menu that opens or shuts its branches, asked for on its rows or on the space under them.
pub(crate) struct Props {
    pub items: Memo<Vec<TreeNode<Arc<str>>>>,
    pub selected: RwSignal<Option<Arc<str>>>,
    pub expanded: RwSignal<HashSet<Arc<str>>>,
    /// The key of what a reader is told the tree is.
    pub label: &'static str,
}

let menu = TreeMenu::new(props.items, props.expanded);

[view]
context_menu on_close:(move || menu.forget()) grow:1 min_width:0 min_height:0
    tree_view slot:"target" items:props.items selection:(Selection::One(props.selected)) expanded:props.expanded
            on_context:(menu.on_context()) label:(strings::text(props.label))
    for row in menu.rows()
        if let Some((command, node)) = row
            item key:(command.label().to_owned()) label:(strings::text(command.label())) on_press:(move || menu.run(command, node.as_ref()))
        else
            separator
