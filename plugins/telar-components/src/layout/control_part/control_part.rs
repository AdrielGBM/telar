//! [`ControlPartContext`]: the membership a control gives the buttons it builds inside itself, which a reader reaches as parts of it rather than as Tab stops of their own.

use telar::Membership;

/// The membership a control gives a button it builds inside itself, as a text input gives its clear button: the control already does from the keyboard what the button does (Escape empties the input, the arrows step a number), so the button is a shortcut for the pointer and no Tab stop. A reader still finds it by its name and presses it, while the keyboard stays with the control. The button is [reached by the control](telar::focus::ReachedBy::Control).
///
/// What a caller sets into the control's slots is not a part of it: a button handed to a text input's `trailing` keeps its own Tab stop, since nothing in the control does what it does. The `action` of a list's or a tree's row is the one slot that is: the grid it makes of the rows walks onto it with the arrows and presses it with Enter or Space.
#[derive(Clone, Copy, Default, Membership)]
pub struct ControlPartContext;
