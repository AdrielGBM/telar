[logic]
use std::sync::Arc;

use telar_components::TreeNode;

use crate::sidebar::listing::Listing;
use crate::sidebar::preview_row::{PreviewRowProps, preview_row};

/// The rows for one level of the previews: a row for each group and each preview in it.
pub(crate) struct Props {
    pub listing: Listing,
    #[props(into)]
    pub nodes: Reactive<Vec<TreeNode<Arc<str>>>>,
    /// How many groups they are under.
    #[props(default)]
    pub depth: usize,
}

let listing = props.listing;
let depth = props.depth;

[view]
col gap:(telar_components::metrics::gap_xs(telar::ControlSize::Regular)) min_width:0
    for node in $props.nodes key node.id.clone()
        preview_row listing:(listing.clone()) node:$node depth:depth
