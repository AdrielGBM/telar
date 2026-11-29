//! The context menu the inspection panels' trees share: opening or shutting a branch with everything under it, or the whole tree, from a secondary press or the context-menu key.

use std::collections::HashSet;
use std::sync::Arc;

use telar::{Children, LayoutError, LayoutItem, Memo, Reactive, RwSignal, signal};
use telar_components::{
    ContextMenuProps, ItemProps, SeparatorProps, TreeNode, context_menu, item, separator,
};

use crate::strings::{self, COLLAPSE, COLLAPSE_ALL, EXPAND, EXPAND_ALL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Expand,
    Collapse,
    ExpandAll,
    CollapseAll,
}

impl Command {
    fn label(self) -> &'static str {
        match self {
            Self::Expand => EXPAND,
            Self::Collapse => COLLAPSE,
            Self::ExpandAll => EXPAND_ALL,
            Self::CollapseAll => COLLAPSE_ALL,
        }
    }
}

/// The rows the menu shows for `node`, in order, `None` standing for a separator: a branch's own first, then the whole tree's.
pub(crate) fn commands(node: Option<&TreeNode<Arc<str>>>) -> Vec<Option<Command>> {
    let mut rows = match node {
        Some(branch) if branch.is_branch() => {
            vec![Some(Command::Expand), Some(Command::Collapse), None]
        }
        _ => Vec::new(),
    };
    rows.extend([Some(Command::ExpandAll), Some(Command::CollapseAll)]);
    rows
}

/// The menu over a tree of `items` whose open branches `expanded` holds.
#[derive(Clone, Copy)]
pub(super) struct TreeMenu {
    items: Memo<Vec<TreeNode<Arc<str>>>>,
    expanded: RwSignal<HashSet<Arc<str>>>,
    /// The row the menu was asked about, `None` for the space under the rows.
    asked: RwSignal<Option<TreeNode<Arc<str>>>>,
}

impl TreeMenu {
    pub(super) fn new(
        items: Memo<Vec<TreeNode<Arc<str>>>>,
        expanded: RwSignal<HashSet<Arc<str>>>,
    ) -> Self {
        Self {
            items,
            expanded,
            asked: signal(None),
        }
    }

    /// What the tree calls when a row asks for its menu.
    pub(super) fn on_context(self) -> impl Fn(TreeNode<Arc<str>>) + 'static {
        move |node| self.asked.set(Some(node))
    }

    pub(crate) fn run(self, command: Command, node: Option<&TreeNode<Arc<str>>>) {
        match command {
            Command::Expand => {
                let under = node.map(within).unwrap_or_default();
                self.expanded.update(|open| open.extend(under));
            }
            Command::Collapse => {
                let under = node.map(within).unwrap_or_default();
                self.expanded
                    .update(|open| open.retain(|id| !under.contains(id)));
            }
            Command::ExpandAll => {
                let every = self.items.with(|items| TreeNode::branch_ids(items));
                self.expanded.set(every.into_iter().collect());
            }
            Command::CollapseAll => self.expanded.set(HashSet::new()),
        }
    }

    /// The tree `tree` builds with the menu over it, asked for on its rows or on the space under them: built inside the menu, so its rows open it.
    pub(super) fn around(
        self,
        tree: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let asked = self.asked;
        let menu = context_menu(
            ContextMenuProps::props()
                .on_close(move || asked.set(None))
                .target(Children::one(tree))
                .children(self.rows())
                .build(),
        )?;
        telar::place_item(menu.layout_node(), |style| {
            style.flex_grow(1.0).min_width(0.0).min_height(0.0)
        });
        Ok(menu)
    }

    fn rows(self) -> Children {
        Children::new(move || {
            let node = self.asked.peek();
            let mut rows = Vec::new();
            for command in commands(node.as_ref()) {
                let row = match command {
                    Some(command) => {
                        let node = node.clone();
                        item(
                            ItemProps::props()
                                .label(Reactive::of(move || strings::text(command.label())))
                                .on_press(move || self.run(command, node.as_ref()))
                                .build(),
                        )?
                    }
                    None => separator(SeparatorProps::props().build())?,
                };
                rows.push(row);
            }
            Ok(rows)
        })
    }
}

/// `node` holding `children`: a branch where there are any, and the leaf it was where there are none, since an element, a reader's node, holds nothing more to open once it has nothing under it.
pub(super) fn with_any(
    node: TreeNode<Arc<str>>,
    children: Vec<TreeNode<Arc<str>>>,
) -> TreeNode<Arc<str>> {
    match children.is_empty() {
        true => node,
        false => node.with_children(children),
    }
}

/// `branch` and every branch under it.
fn within(branch: &TreeNode<Arc<str>>) -> Vec<Arc<str>> {
    TreeNode::branch_ids(std::slice::from_ref(branch))
}

#[cfg(test)]
#[path = "tree_menu.test.rs"]
mod tests;
