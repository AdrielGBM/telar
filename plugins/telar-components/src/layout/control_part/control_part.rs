//! [`ControlPartContext`]: the membership a control gives the buttons it builds inside itself, which a reader reaches as parts of it rather than as Tab stops of their own; and [`PartMember`], how a control reads it, the cell of a grid's row it joins in a row's `action`, or the toolbar whose cursor walks it.

use telar::focus::{FocusId, ReachedBy};

use telar::{
    Axis, ConsumedKeys, ItemCursor, Key, MemberId, Membership, NodeId, OwnerCell, RwSignal,
    use_membership,
};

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
/// - **An item of a toolbar.** In a [`toolbar`](crate::toolbar), or among the items of a [`toggle_group`](crate::toggle_group), it is what the [`ItemCursor`] walks: the arrows reach it and Enter or Space press it while the toolbar keeps the keyboard, and it says when it is [pressed](Self::pressed), which brings the keyboard there. A hint around it shows while that cursor rests on it, as in a grid.
///
/// Anywhere else it is a Tab stop of its own, and a hint around it shows for focus alone. A control that holds the keyboard to type or to walk keys of its own, a text field, a slider or a select, is [entered](Self::entered) in a toolbar, as an [`input_frame`](crate::input_frame) says for what is typed into it; in a row's `action` it is a cell the grid's cursor rests on and Enter hands the keyboard to, with nothing to say, its hint showing while the cursor rests on that cell.
#[derive(Clone, Copy)]
pub struct PartMember {
    reach: Reach,
    item: OwnerCell<Option<MemberId>>,
}

#[derive(Clone, Copy)]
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
        } else if let Some(toolbar) = use_membership::<ItemCursor>() {
            Reach::Item(toolbar)
        } else {
            use_membership::<ActionCellContext>().map_or(Reach::Alone, Reach::Cell)
        };
        Self {
            reach,
            item: OwnerCell::new(None),
        }
    }

    /// How the control whose focus id is written into `held` is reached, for its `reached_by:`: by the control it is a part of, by the cursor of the grid whose row's cell it becomes or of the toolbar whose item it becomes, or `None`, a Tab stop of its own. A toolbar's cursor passes over it while `available` reads false, as while it is disabled. Call it once, as the control builds.
    pub fn reached_by(
        &self,
        held: RwSignal<Option<FocusId>>,
        available: impl Fn() -> bool + 'static,
    ) -> Option<ReachedBy> {
        match &self.reach {
            Reach::Alone => None,
            Reach::Control => Some(ReachedBy::Control),
            Reach::Cell(row) => Some(row.claim(held)),
            Reach::Item(toolbar) => {
                let (toolbar, item) = (*toolbar, toolbar.claim(available, held));
                self.item.update(|own| *own = Some(item));
                Some(ReachedBy::from(move || toolbar.reach(item)))
            }
        }
    }

    /// Makes the control, which keeps keys of its own, a slider stepped with the arrows or a line typed into, an item of the toolbar it stands in that is entered before it is worked ([`ItemCursor::claim_entered`]): the toolbar's cursor rests on it, Enter or a press on it hands it the keyboard, Escape brings the keyboard back to the toolbar, and Tab from it leaves the toolbar. `held` holds its focus id and `around` the box it is worked in, its own or one around it; the cursor passes over it while `available` reads false. Call it once, as the control builds; nothing anywhere else, a grid's row entering whatever its `action` holds by itself.
    pub fn entered(
        &self,
        held: RwSignal<Option<FocusId>>,
        around: RwSignal<Option<NodeId>>,
        available: impl Fn() -> bool + 'static,
    ) {
        if let Reach::Item(toolbar) = &self.reach {
            toolbar.claim_entered(available, held, around);
        }
    }

    /// The control was pressed: an item of a toolbar takes the toolbar's cursor and brings it the keyboard, without a ring. Say it from its `on_press`, before anything else the press does; nothing anywhere else.
    pub fn pressed(&self) {
        if let (Reach::Item(toolbar), Some(item)) = (&self.reach, self.item.get()) {
            toolbar.select(item);
        }
    }

    /// Lets the control answer the keys `keeps` reads through `answer`, which says whether it took the key, while a toolbar's cursor rests on it ([`ItemCursor::hears`]): the downward arrow of a button that opens a menu. Nothing anywhere else, where the control's own `on_key:` hears them.
    pub fn hears(
        &self,
        answer: impl Fn(&Key) -> bool + 'static,
        keeps: impl Fn() -> ConsumedKeys + 'static,
    ) {
        if let (Reach::Item(toolbar), Some(item)) = (&self.reach, self.item.get()) {
            toolbar.hears(item, answer, keeps);
        }
    }

    /// The way the items of the toolbar the control stands in run; `None` anywhere else.
    pub fn axis(&self) -> Option<Axis> {
        match &self.reach {
            Reach::Item(toolbar) => Some(toolbar.axis()),
            Reach::Alone | Reach::Control | Reach::Cell(_) => None,
        }
    }

    /// Whether the cursor of the grid whose row the control joined, or of the toolbar it stands in, rests on a control at or inside `node` while the grid or the toolbar holds the keyboard and shows it: what a hint around a control shows for as well as for focus within it. Reactive; never outside a grid's row or a toolbar.
    pub fn shows_cursor_within(&self, node: NodeId) -> bool {
        match &self.reach {
            Reach::Cell(row) => row.shows_cursor_within(node),
            Reach::Item(toolbar) => toolbar.shows_cursor_within(node),
            Reach::Alone | Reach::Control => false,
        }
    }
}
