//! The sidebar: a search field over the previews, grouped by their title path, with a context menu on a secondary press or a long press.

mod context;
mod listing;
mod model;

telar::rsx_modules!();

use std::sync::Arc;

use telar::preview::PreviewEntry;
use telar::{Memo, NodeId, RwSignal, effect, focus, memo, signal};
use telar_components::TreeNode;

use crate::snapshot::SnapshotReview;
use crate::state::WorkshopState;
use crate::strings::{self, SNAPSHOT_DRIFT};
use listing::Listing;

pub(crate) use model::{group_ids, groups_holding, listed};

/// The detail a preview's row carries: "Drifted" while the last test run failed one of its snapshots, which a reader hears as the row's description, and nothing otherwise.
fn drift(review: &SnapshotReview, entry: &PreviewEntry) -> Option<String> {
    (review.drifted(entry.id) > 0).then(|| strings::text(SNAPSHOT_DRIFT))
}

/// What the sidebar's search and its rows share.
pub(crate) struct Panel {
    state: WorkshopState,
    items: Memo<Vec<TreeNode<Arc<str>>>>,
    listing: Listing,
    /// The box its rows are drawn in, while it lists any.
    rows: RwSignal<Option<NodeId>>,
    /// The row a context menu was asked about, `None` for the space under the rows.
    asked: RwSignal<Option<TreeNode<Arc<str>>>>,
}

impl Panel {
    pub(crate) fn new(state: &WorkshopState) -> Self {
        let search = state.search();
        let source = state.clone();
        let review = state.snapshots().clone();
        let items = memo(move || {
            search.with(|query| model::tree(source.entries(), query, |entry| drift(&review, entry)))
        });
        let asked = signal(None);
        Self {
            state: state.clone(),
            items,
            listing: Listing::new(state, asked),
            rows: signal(None),
            asked,
        }
    }

    /// Opens every group holding a match of the search, so what the search found is on screen.
    pub(crate) fn reveal_matches(&self) {
        let (search, expanded, items) = (self.state.search(), self.state.expanded(), self.items);
        effect(move || {
            if search.with(|query| query.trim().is_empty()) {
                return;
            }
            let groups = items.with(|items| TreeNode::branch_ids(items));
            if !expanded.peek_with(|open| groups.iter().all(|id| open.contains(id))) {
                expanded.update(|open| open.extend(groups));
            }
        });
    }

    fn focus_rows(&self) {
        if let Some(rows) = self.rows.peek()
            && !self.items.with(Vec::is_empty)
        {
            focus::focus_first_in(rows);
        }
    }

    /// Selects the first preview the search finds and takes the keyboard to its row; from the drawer, it shuts the drawer instead, so the canvas showing it is in view.
    fn pick_first_match(&self) {
        let first = self
            .items
            .with(|items| first_leaf(items).map(|leaf| leaf.id.clone()));
        if let Some(id) = first {
            let in_drawer = self.state.sidebar().in_drawer();
            self.state.pick(&id);
            if !in_drawer {
                self.listing.focus(&id);
            }
        }
    }
}

fn first_leaf(nodes: &[TreeNode<Arc<str>>]) -> Option<&TreeNode<Arc<str>>> {
    nodes.iter().find_map(|node| match node.is_branch() {
        true => first_leaf(node.child_nodes()),
        false => Some(node),
    })
}

#[cfg(test)]
#[path = "sidebar.test.rs"]
mod tests;
