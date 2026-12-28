[logic]
use crate::layout::control_part::control_part::ControlPartContext;

/// The buttons a control builds inside itself, reached as parts of it ([`ControlPartContext`]) and laid out by the box they stand in.
pub(crate) struct Props {
    /// The buttons.
    #[props(default)]
    pub children: Children,
}

[view]
row contents
    children props.children member_of:(ControlPartContext)
