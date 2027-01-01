//! The sidebar's context menu: what a secondary press, a long press or the context-menu key offers on a preview, on a group, or on the empty space under the rows.

use std::collections::HashSet;
use std::sync::Arc;

use telar_components::TreeNode;

use super::model;
use crate::canvas::states::open_in_editor;
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{
    COLLAPSE_ALL, COLLAPSE_GROUP, COPY_LINK, EXPAND_ALL, EXPAND_GROUP, OPEN_IN_EDITOR, SHOW_CANVAS,
    SHOW_DOCS, SHOW_MATRIX,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Show(ViewMode),
    CopyLink,
    OpenInEditor,
    ExpandGroup,
    CollapseGroup,
    ExpandAll,
    CollapseAll,
}

impl Command {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Show(ViewMode::Canvas) => SHOW_CANVAS,
            Self::Show(ViewMode::Matrix) => SHOW_MATRIX,
            Self::Show(ViewMode::Docs) => SHOW_DOCS,
            Self::CopyLink => COPY_LINK,
            Self::OpenInEditor => OPEN_IN_EDITOR,
            Self::ExpandGroup => EXPAND_GROUP,
            Self::CollapseGroup => COLLAPSE_GROUP,
            Self::ExpandAll => EXPAND_ALL,
            Self::CollapseAll => COLLAPSE_ALL,
        }
    }
}

/// What the menu offers on `node`, in order, a rule between one group and the next.
pub(super) fn commands(
    state: &WorkshopState,
    node: Option<&TreeNode<Arc<str>>>,
) -> Vec<Vec<Command>> {
    let mut groups = match node {
        Some(group) if group.is_branch() => {
            vec![vec![Command::ExpandGroup, Command::CollapseGroup]]
        }
        Some(preview) => {
            let mut source = vec![Command::CopyLink];
            if written_in_a_known_file(state, &preview.id) {
                source.push(Command::OpenInEditor);
            }
            let views = [ViewMode::Canvas, ViewMode::Matrix, ViewMode::Docs];
            vec![views.map(Command::Show).to_vec(), source]
        }
        None => Vec::new(),
    };
    groups.push(vec![Command::ExpandAll, Command::CollapseAll]);
    groups
}

fn written_in_a_known_file(state: &WorkshopState, id: &str) -> bool {
    state
        .entries()
        .iter()
        .any(|entry| entry.id == id && !entry.file.is_empty())
}

pub(super) fn run(state: &WorkshopState, command: Command, node: Option<&TreeNode<Arc<str>>>) {
    let id = node.map(|node| node.id.clone());
    match command {
        Command::Show(view) => {
            if id.is_some_and(|id| state.pick(&id)) {
                state.view().set(view);
            }
        }
        Command::CopyLink => {
            if id.is_some_and(|id| state.select(&id)) {
                state.copy_link();
            }
        }
        Command::OpenInEditor => {
            let entry = id.and_then(|id| state.entries().iter().find(|entry| *entry.id == *id));
            if let Some(entry) = entry {
                open_in_editor(entry.file, entry.line);
            }
        }
        Command::ExpandGroup => {
            let groups = node.map(within).unwrap_or_default();
            state.expanded().update(|open| open.extend(groups));
        }
        Command::CollapseGroup => {
            let groups = node.map(within).unwrap_or_default();
            state
                .expanded()
                .update(|open| open.retain(|id| !groups.contains(id)));
        }
        Command::ExpandAll => {
            let every: HashSet<Arc<str>> = model::group_ids(state.entries()).into_iter().collect();
            state.expanded().set(every);
        }
        Command::CollapseAll => state.expanded().set(HashSet::new()),
    }
}

fn within(group: &TreeNode<Arc<str>>) -> Vec<Arc<str>> {
    TreeNode::branch_ids(std::slice::from_ref(group))
}
