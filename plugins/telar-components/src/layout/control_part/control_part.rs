//! [`ControlPartContext`]: the membership a control gives the buttons it builds inside itself, which a reader reaches as parts of it rather than as Tab stops of their own; and [`PartMember`], how a control reads it, the cell of a grid's row it joins in a row's `action`, or the toolbar whose cursor walks it.

use telar::focus::{FocusId, ReachedBy};
use telar::{ItemCursor, Membership, NodeId, RwSignal, use_membership};

use crate::shared::row_cells::ActionCellContext;

/// The membership a control gives a button it builds inside itself, as a text input gives its clear button: the control already does from the keyboard what the button does (Escape empties the input, the arrows step a number), so the button is a shortcut for the pointer and no Tab stop. A reader still finds it by its name and presses it, while the keyboard stays with the control. The button is [reached by the control](telar::focus::ReachedBy::Control).
///
/// What a caller sets into the control's slots is not a part of it: a button handed to a text input's `trailing` keeps its own Tab stop, since nothing in the control does what it does.
#[derive(Clone, Copy, Default, Membership)]
pub struct ControlPartContext;

/// How a control is reached when it is no Tab stop of its own, found once with [`find`](Self::find) as it builds: every control a person presses, first-party or a plugin's own, reads it.
///
/// - **A part of a control.** Built with [`ControlPartContext`], it is [reached by that control](ReachedBy::Control): a reader finds it by its name and presses it, while the keyboard stays with the control.
/// - **A cell of a grid's row.** Set in the `action` of a [`list`](crate::list)'s `item` or of a [`tree_view`](crate::tree_view), it is a cell of its own of the row, which the grid's cursor rests on: the arrows reach it and Enter or Space press it while the grid keeps the keyboard, and a reader moving to it moves the cursor onto it. A hint around it shows while the cursor rests on it, as it does while a control holds focus ([`shows_cursor_within`](Self::shows_cursor_within)).
/// - **An item of a toolbar.** A [`button`](crate::button) in a [`toolbar`](crate::toolbar) claims its place among the items itself, through the toolbar's [`ItemCursor`]; a hint around it shows while that cursor rests on it, as in a grid.
///
/// Anywhere else it is a Tab stop of its own, and a hint around it shows for focus alone. A control that holds the keyboard to type or to walk keys of its own, a text field, a slider or a select, does not read it: in a row's `action` it is a cell the grid's cursor rests on and Enter hands the keyboard to, its hint showing while the cursor rests on that cell.
#[derive(Clone)]
pub struct PartMember(Reach);

#[derive(Clone)]
enum Reach {
    Alone,
    Control,
    Cell(ActionCellContext),
    Item(ItemCursor),
}

impl PartMember {
    /// The control, the grid's row or the toolbar the control being built is a part of, if any.
    pub fn find() -> Self {
        let reach = if use_membership::<ControlPartContext>().is_some() {
            Reach::Control
        } else if let Some(row) = use_membership::<ActionCellContext>() {
            Reach::Cell(row)
        } else {
            use_membership::<ItemCursor>().map_or(Reach::Alone, Reach::Item)
        };
        Self(reach)
    }

    /// How the control whose focus id is written into `held` is reached, for its `reached_by:`: by the control it is a part of, by the cursor of the grid whose row's cell it becomes, or `None`, a Tab stop of its own, which a toolbar's item answers too, since a `button` claims its place through the toolbar's [`ItemCursor`] itself. Call it once, as the control builds.
    pub fn reached_by(&self, held: RwSignal<Option<FocusId>>) -> Option<ReachedBy> {
        match &self.0 {
            Reach::Alone | Reach::Item(_) => None,
            Reach::Control => Some(ReachedBy::Control),
            Reach::Cell(row) => Some(row.claim(held)),
        }
    }

    /// Whether the cursor of the grid whose row the control joined, or of the toolbar it stands in, rests on a control at or inside `node` while the grid or the toolbar holds the keyboard and shows it: what a hint around a control shows for as well as for focus within it. Reactive; never outside a grid's row or a toolbar.
    pub fn shows_cursor_within(&self, node: NodeId) -> bool {
        match &self.0 {
            Reach::Cell(row) => row.shows_cursor_within(node),
            Reach::Item(toolbar) => toolbar.shows_cursor_within(node),
            Reach::Alone | Reach::Control => false,
        }
    }
}
