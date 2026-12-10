//! What the context menu the inspection panels' trees share does: opening or shutting a branch with everything under it, or the whole tree, from a secondary press, a long press or the context-menu key.

use std::collections::HashSet;
use std::sync::Arc;

use telar::{Memo, RwSignal, signal};
use telar_components::TreeNode;

use crate::strings::{COLLAPSE, COLLAPSE_ALL, EXPAND, EXPAND_ALL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Expand,
    Collapse,
    ExpandAll,
    CollapseAll,
}

impl Command {
    /// The key of what its row says.
    pub(crate) fn label(self) -> &'static str {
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
pub(crate) struct TreeMenu {
    items: Memo<Vec<TreeNode<Arc<str>>>>,
    expanded: RwSignal<HashSet<Arc<str>>>,
    /// The row the menu was asked about, `None` for the space under the rows.
    asked: RwSignal<Option<TreeNode<Arc<str>>>>,
}

impl TreeMenu {
    pub(crate) fn new(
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
    pub(crate) fn on_context(self) -> impl Fn(TreeNode<Arc<str>>) + 'static {
        move |node| self.asked.set(Some(node))
    }

    /// The menu's rows for the row it was asked about, read as they are built rather than followed: each command with that row, `None` standing for a separator.
    pub(crate) fn rows(self) -> Vec<Option<(Command, Option<TreeNode<Arc<str>>>)>> {
        let node = self.asked.peek();
        commands(node.as_ref())
            .into_iter()
            .map(|command| command.map(|command| (command, node.clone())))
            .collect()
    }

    /// Lets go of the row the menu was asked about, as it closes.
    pub(crate) fn forget(self) {
        self.asked.set(None);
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
