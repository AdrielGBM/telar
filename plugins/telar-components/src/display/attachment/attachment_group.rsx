[logic]
use crate::shared;
use telar::{ControlSize, Membership};

/// What an [`attachment`](crate::attachment) built in a list of them belongs to, of which it is an item: an [`attachment_group`](crate::attachment_group)'s row, which it keeps its width in, scrolled along rather than squeezed, or a [`file_input`](crate::file_input)'s list of the files picked, across which it stretches.
#[derive(Clone, Membership)]
pub(crate) struct AttachmentListContext {
    pub(crate) keeps_width: bool,
}

/// A row of [`attachment`](crate::attachment)s, the files attached to a message being written or to one sent, side by side from the start of the line, each as wide as it is placed, scrolled along when they run past its end.
///
/// The row comes to rest with an attachment at its start, its edges fading where there is more of it; right to left it runs from the right. A mouse slides it along by dragging it or by turning its wheel, as a finger does by swiping, toward the end as the wheel turns toward the reader. A reader hears a list named by its `label`, each attachment an item of it. Where nothing in it takes the keyboard, attachments with no buttons and no press, and it runs past its end, the row is a Tab stop of its own, named by the label too, that the arrow keys scroll.
pub struct Props {
    /// What the group is called: its name to a reader, never drawn.
    #[props(into)]
    pub label: Reactive<String>,
    /// The attachments, in the order they come.
    #[props(default)]
    pub children: Children,
    /// How large the space between the attachments is, as [`ControlSize`] works it out: the size the attachments are drawn at.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let items = {
    let children = props.children.clone();
    Children::new(move || {
        children.build_with_membership(AttachmentListContext { keeps_width: true })
    })
};

[view]
col min_width:0
    scroll a11y_label:$props.label snap_x:start fade_edges drag_scrolls wheel_scrolls_sideways width:100% min_width:0
            margin_top:(-shared::LINE_ROOM) margin_bottom:(-shared::LINE_ROOM) pad_y:(shared::LINE_ROOM)
        row role:list a11y_label:$props.label gap:(shared::gap_sm(size)) align:start
            children items
