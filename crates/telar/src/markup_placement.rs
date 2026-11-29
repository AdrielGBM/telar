//! [`InFlow`]: what a `.rsx` call that places the item a component returns asks of the component's props.

/// Props whose component returns an item standing where its call does, so a call may place it (`width:`, `grow:`, `self:`). `#[derive(Props)]` implements it for every props struct but one marked `#[props(layer)]`, whose component draws on a layer of its own, a dialog or a notice.
#[diagnostic::on_unimplemented(
    message = "the component taking `{Self}` draws on a layer of its own, not where its call stands, so a call has nothing to place",
    label = "placed here",
    note = "size it through its props"
)]
pub trait InFlow {}

/// Hands `props` on as they are, for a call that places the item its component returns: a compile error for a component drawn on a layer of its own. Taking the props the call built, rather than naming the props type, holds for a generic component too, whose instance the call infers.
#[doc(hidden)]
pub fn in_flow<P: InFlow>(props: P) -> P {
    props
}
