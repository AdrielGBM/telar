[logic]
use crate::shared;
use telar::{Axis, ControlSize, ItemCursor};

/// One tab stop for all its items: Tab enters and leaves, the arrows walk the items, Home and End jump to the first and last, Enter and Space press the current one, and Enter alone follows one that is a link.
///
/// Every [`button`](crate::button) inside it is one of its items, whether drawn as words or as an icon, and one with a `to` is announced as a link; a button in a menu or a popover opened from one of them is not. The arrows walk the items in the order they are drawn, one an `if` adds in the middle included, and skip one that is disabled or hidden.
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

[view]
box role:toolbar walks:bar a11y_label:$props.label axis:(props.orientation) align:center
    row axis:(props.orientation) gap:(shared::gap_xs(ControlSize::Regular)) align:center
        children props.children member_of:bar
