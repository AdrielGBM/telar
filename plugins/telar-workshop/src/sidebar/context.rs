//! The sidebar's context menu: what a secondary press, a long press or the context-menu key offers on a preview, on a group, or on the empty space under the rows.

use std::collections::HashSet;
use std::sync::Arc;

use telar::__markup::{MarkupCall, markup};
use telar::RwSignal;
use telar_components::{ItemProps, NoKey, Rows, SeparatorProps, TreeNode, item, separator};

use super::model;
use crate::canvas::states::open_in_editor;
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{
    self, COLLAPSE_ALL, COLLAPSE_GROUP, COPY_LINK, EXPAND_ALL, EXPAND_GROUP, OPEN_IN_EDITOR,
    SHOW_CANVAS, SHOW_DOCS, SHOW_MATRIX,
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
    fn label(self) -> &'static str {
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

/// The rows the menu shows for `node`, in order, `None` standing for a separator.
pub(super) fn commands(
    state: &WorkshopState,
    node: Option<&TreeNode<Arc<str>>>,
) -> Vec<Option<Command>> {
    let mut rows = match node {
        Some(group) if group.is_branch() => {
            vec![
                Some(Command::ExpandGroup),
                Some(Command::CollapseGroup),
                None,
            ]
        }
        Some(preview) => {
            let mut rows = vec![
                Some(Command::Show(ViewMode::Canvas)),
                Some(Command::Show(ViewMode::Matrix)),
                Some(Command::Show(ViewMode::Docs)),
                None,
                Some(Command::CopyLink),
            ];
            if written_in_a_known_file(state, &preview.id) {
                rows.push(Some(Command::OpenInEditor));
            }
            rows.push(None);
            rows
        }
        None => Vec::new(),
    };
    rows.extend([Some(Command::ExpandAll), Some(Command::CollapseAll)]);
    rows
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
            if id.is_some_and(|id| state.select(&id)) {
                state.view().set(view);
                state.sidebar_drawer().set_if_changed(false);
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

/// The menu's rows, about the row `asked` holds as it opens: `None` for the space under the rows.
pub(super) fn rows(
    state: &WorkshopState,
    asked: RwSignal<Option<TreeNode<Arc<str>>>>,
) -> Rows<NoKey> {
    let state = state.clone();
    markup(move |rows| {
        let node = asked.peek();
        for command in commands(&state, node.as_ref()) {
            match command {
                Some(command) => {
                    let (state, node) = (state.clone(), node.clone());
                    let row = ItemProps::props()
                        .label(strings::reactive(command.label()))
                        .on_press(move |_| run(&state, command, node.as_ref()))
                        .build();
                    MarkupCall::call(rows, row, item)?;
                }
                None => MarkupCall::call(rows, SeparatorProps::props().build(), separator)?,
            }
        }
        Ok(())
    })
}
