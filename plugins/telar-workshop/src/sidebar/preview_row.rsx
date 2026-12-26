[logic]
use std::sync::Arc;

use telar::{ControlSize, NodeId};
use telar_components::{SidebarGroupProps, SidebarItemProps, TagProps};
use telar_components::{TreeNode, sidebar_group, sidebar_item, tag};

use crate::sidebar::listing::Listing;
use crate::sidebar::preview_rows::{PreviewRowsProps, preview_rows};
use crate::strings::{self, PREVIEW_COUNT};

/// The row for `node`: a preview is an item that selects it, tagged while the last test run failed a snapshot of it, and a group counts its previews over their rows, as a group of the sidebar at the first level and as an item under it.
pub(crate) struct Props {
    pub listing: Listing,
    #[props(into)]
    pub node: Reactive<TreeNode<Arc<str>>>,
    pub depth: usize,
}

let (listing, node, depth) = (props.listing, props.node, props.depth);
let id = untrack(|| node.get()).id;
let is_group = untrack(|| node.get()).is_branch();
let row: RwSignal<Option<NodeId>> = signal(None);
listing.lists(node, depth, row);
let asks = listing.asked_with_pointer(node);
let name = Reactive::of(move || node.get().label.to_string());
let detail = memo(move || node.get().detail.map(|detail| detail.to_string()));
let count = move || detail.get().unwrap_or_default();
let counted = move || strings::text_with(PREVIEW_COUNT, &count());
let under = Reactive::of(move || node.get().child_nodes().to_vec());
let open = listing.open(&id);
let current = listing.shows(&id);
let pick = listing.picks(&id);

[view]
col track_node_id:row on_context_menu:asks min_width:0
    if is_group && depth == 0
        sidebar_group label:name collapsible open:open
            tag slot:"trailing" label:(count()) a11y_label:(counted()) size:ControlSize::Small tone:ink variant:ghost
            preview_rows listing:(listing.clone()) nodes:under depth:(depth + 1)
    else if is_group
        sidebar_item label:name open:open
            tag slot:"trailing" label:(count()) a11y_label:(counted()) size:ControlSize::Small tone:ink variant:ghost
            preview_rows listing:(listing.clone()) nodes:under depth:(depth + 1)
    else
        sidebar_item label:name current:$current on_press:pick
            box slot:"trailing"
                if let Some(drifted) = $detail
                    tag label:drifted size:ControlSize::Small tone:danger
