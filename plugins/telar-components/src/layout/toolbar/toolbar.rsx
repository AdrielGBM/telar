[logic]
use crate::shared;
use telar::{Axis, ControlSize, ItemCursor, NodeId};

/// One tab stop for all its items: Tab enters and leaves, the arrows walk the items, Home and End jump to the first and last, Enter and Space press the current one, and Enter alone follows one that is a link.
///
/// Every control a person presses inside it is one of its items: a [`button`](crate::button), drawn as words or as an icon, one that opens a [`menu`](crate::menu) included, a [`link`](crate::link), a [`switch`](crate::switch), a [`checkbox`](crate::checkbox), a filter [`tag`](crate::tag), an [`avatar`](crate::avatar) that opens something, each page of a [`pagination`](crate::pagination) and crumb of a [`breadcrumb`](crate::breadcrumb), each item of a [`toggle_group`](crate::toggle_group) and each radio of a [`radio_group`](crate::radio_group), which the arrows pass without choosing it, Enter or Space choosing it; a control in a menu or a popover opened from one of them is not. A control that keeps keys of its own is an item too, a field such as a [`text_input`](crate::text_input), a [`code_input`](crate::code_input) or a [`select`](crate::select), and each thumb of a [`slider`](crate::slider): the cursor rests on it, Enter hands it the keyboard, opening a select, and so does a press on it, the arrows it uses are its own from then on, the others walk on from it, Escape brings the keyboard back to the toolbar and Tab leaves both. What walks a list or a page of its own, a [`tabs`](crate::tabs) or a [`list`](crate::list), is no control and keeps a stop of its own, and a [`date_picker`](crate::date_picker), a whole calendar, is refused. The arrows walk the items in the order they are drawn, one an `if` adds in the middle included, and skip one that is disabled or hidden.
#[props(former(vertical = orientation))]
pub struct Props {
    /// What the toolbar is for, the name a reader hears it by: "Formatting", "Canvas".
    #[props(into)]
    pub label: Reactive<String>,
    /// The way the items run: side by side from the inline start, the left and right arrows moving between them (`horizontal`, the default), or one under the other, the up and down arrows moving between them (`vertical`), each item's hint then shown beside it, toward the end the surface reads to, rather than below it.
    pub orientation: Axis = Axis::Horizontal,
    /// The items, laid out along the toolbar.
    #[props(default)]
    pub children: Children,
}

let bar = ItemCursor::new(props.orientation);
let node: RwSignal<Option<NodeId>> = signal(None);
shared::acts_on_what_was_focused(node);

[view]
box role:toolbar walks:bar track_node_id:node a11y_label:$props.label axis:(props.orientation) align:center
    row axis:(props.orientation) gap:(shared::gap_xs(ControlSize::Regular)) align:center
        children props.children member_of:bar
