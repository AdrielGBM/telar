//! What generated code reaches the kernel through: the calls a view becomes, the conversions an attribute's value goes through and the keywords it may be written as. A `.rsx` file writes none of it by name, and it changes with the transpiler.

#[cfg(feature = "runtime")]
pub mod kw;
#[cfg(feature = "runtime")]
mod markup_declared;
mod markup_filled;
mod markup_number;
mod markup_option;
mod markup_placement;

#[cfg(feature = "runtime")]
pub use markup_declared::{
    DeclaringIf, Handed, HandsItself, Said, SaysItself, built_with, follow_declared,
    follow_or_default,
};
pub use markup_filled::{Filled, PropSlot};
pub use markup_number::{Float, Int, PropNumber};
pub use markup_option::{PropOption, prop_kind, prop_shape};
pub use markup_placement::{InFlow, in_flow};
#[cfg(feature = "runtime")]
pub use platform_core::route_parts;
#[cfg(feature = "runtime")]
pub use reactive_core::{Leased, reads_state, without_state};
#[cfg(feature = "runtime")]
pub use ui_core::{
    ChildrenSink, LoopAlone, LoopBeside, Markup, MarkupCall, MarkupCallKeys, MarkupEach,
    MarkupFlow, MarkupNode, MarkupPositional, MarkupVirtual, MarkupVirtualBeside,
    MarkupVirtualPositional, PlacedIn, TextRuns, Unscrolled, WindowedBy, branch_cell, branches,
    lease_branch, lease_places, lease_rows, logical_border_radius, logical_border_widths,
    logical_insets, markup, markup_if, slots_as_items, swapped_branches, text_runs, virtual_loop,
    virtual_loop_positional,
};

/// The closure an overlay's `on_dismiss:` is written as, held as its handler: what tells the closure the type it is handed.
#[cfg(feature = "runtime")]
pub fn on_dismiss(
    dismiss: impl Fn(ui_core::CloseRequest) + 'static,
) -> ui_core::KeptHandler<fn(ui_core::CloseRequest)> {
    dismiss.into()
}
