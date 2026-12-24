[logic]
use crate::display::attachment::attachment_group::AttachmentListContext;
use crate::shared;
use telar::ControlSize;

/// A column of [`attachment`](crate::attachment)s stretched across it, a reader hearing a list with each attachment an item of it: the files a [`file_input`](crate::file_input) lists.
pub(crate) struct Props {
    /// The attachments, in the order they come.
    #[props(default)]
    pub children: Children,
    /// How large the space between the attachments is: the size they are drawn at.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let listed = AttachmentListContext { keeps_width: false };

[view]
col role:list align:stretch gap:(shared::gap_xs(size))
    children props.children member_of:listed
