//! [`ControlPartContext`]: the membership a control gives the buttons it builds inside itself, which a reader reaches as parts of it rather than as Tab stops of their own.

use telar::Membership;

/// The membership a control gives a button it builds inside itself, as a text input gives its clear button: the control already does from the keyboard what the button does (Escape empties the input, the arrows step a number), so the button is a shortcut for the pointer and no Tab stop. A reader still finds it by its name and presses it, while the keyboard stays with the control. The button is [reached by the control](telar::focus::ReachedBy::Control), so a box naming the control counts the control alone and names it.
///
/// What a caller sets into the control's slots is not a part of it: a button handed to a text input's `trailing` keeps its own Tab stop, since nothing in the control does what it does.
#[derive(Clone, Copy, Default)]
pub struct ControlPartContext;

impl Membership for ControlPartContext {}
