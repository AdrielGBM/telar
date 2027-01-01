[logic]
use std::rc::Rc;
use std::sync::Arc;

use telar_components::{
    ContextMenuProps, ItemProps, SeparatorProps, TreeNode, context_menu, item, separator,
};

use crate::sidebar::Panel;
use crate::sidebar::context::{commands, run};
use crate::sidebar::listed_previews::{ListedPreviewsProps, listed_previews};
use crate::strings;

/// The previews of the workshop, grouped by their title path and narrowed by the search, with what acts on the one a secondary press, a long press or the context-menu key asks about, or on all of them from the empty space under the rows.
pub(crate) struct Props {
    pub panel: Rc<Panel>,
}

let panel = props.panel;
let (state, asked) = (panel.state.clone(), panel.asked);

[view]
context_menu on_close:(move || asked.set(None)) grow:1
    listed_previews slot:"target" panel:(panel.clone()) grow:1
    view offered with:(asked.peek())

[view "offered" with:(node: Option<TreeNode<Arc<str>>>)]
for (at, group) in commands(&state, node.as_ref()).into_iter().enumerate()
    if at > 0
        separator
    for command in group
        item label:(strings::text(command.label())) on_press:(move |_| run(&state, command, node.as_ref()))
