[logic]
use telar::{Axis, Joined};

/// Controls joined into one shape: a split button, a value with its unit, an input with a button beside it, buttons that belong together.
///
/// The controls stand edge to edge, each keeping its own `size`, stretched to one height across a row and one width down a column. Any control with a principal surface is joined by it with no part of it knowing, so a [`button`](crate::button) beside a [`menu`](crate::menu) makes a split button and a [`text_input`](crate::text_input) beside one makes a field with an action: both corners are square on each side that meets a neighbor, the frames there overlap so one line stands between them, and the one hovered, holding focus or turned on is drawn over its neighbors. Text drawn as part of the shape, "https://" before an address, is a box marked as a control's surface (`surface` written bare), named with its own words (`a11y_label:`), since the group reads its name in place of words drawn in it outside a control. A [`separator`](crate::separator) among controls with no frame of their own runs across the way they do. One joined inside another takes the outer one's joined sides too, and groups set apart by a gap stand in a row of their own. In right-to-left text a row's squared corners follow the reading direction.
///
/// A reader hears a group named by `label`, and Tab visits each control in it, since each is an action of its own; a set of buttons standing for one state, one of them pressed, is a [`toggle_group`](crate::toggle_group), which is one stop.
pub struct Props {
    /// What the controls do together, the name a reader hears the group by: "Export", "Website address".
    #[props(into)]
    pub label: Reactive<String>,
    /// The way the controls run: side by side from the inline start (`horizontal`, the default), or one under the other (`vertical`).
    pub orientation: Axis = Axis::Horizontal,
    /// The controls, joined in the order they are written.
    #[props(default)]
    pub children: Children,
}

let joined = Joined::new(props.orientation);

[view]
box role:group a11y_label:$props.label axis:(props.orientation) align:stretch joins:joined
    children props.children member_of:joined
