//! What a list or a tree walked as a grid, once a row holds an action, shares with a table walked as one: the cell at a row's end holding the caller's control, pressed from the grid's keyboard, and the keys a grid keeps beyond its role's.

use std::rc::Rc;

use telar::{
    ChordModifiers, ConsumedKeys, FocusRing, LayoutError, LayoutItem, LayoutStyle, RectStyle,
    StyledContainer,
    focus::{self, AccessAction, Role},
};

use crate::shared::collection::{CollectionState, Entry, RowCell, RowPart};

/// A list or a tree whose rows are walked cell by cell, the state its cursor keeps.
pub(crate) trait CellRows<E: Entry>: 'static {
    /// The cursor, the selection and the built cells of the rows.
    fn cells(&self) -> &CollectionState<E, RowCell<E::Key>>;
}

/// Home and End with Ctrl or Command, Shift or not: the keys that take a grid's cursor to its first cell and its last.
pub(crate) fn corner_keys() -> ConsumedKeys {
    use ChordModifiers as M;
    [M::CTRL, M::META, M::CTRL.with(M::META)]
        .into_iter()
        .flat_map(|held| [held, held.with(M::SHIFT)])
        .fold(ConsumedKeys::EMPTY, |keys, held| {
            keys | ConsumedKeys::EDGES.chord(held)
        })
}

/// The cell at the end of the row `row` of `rows`, holding `action`, the caller's control built as a part of the grid rather than as a Tab stop of its own, laid out as `shape` says. The cursor rests on that control, as a reader hears it by its own role and name, the cell named by it; `ring` is drawn round the cell while it does, and a press anywhere on the cell presses the control.
pub(crate) fn action_cell<E: Entry + 'static, H: CellRows<E>>(
    rows: &Rc<H>,
    row: &E::Key,
    shape: impl Fn() -> LayoutStyle + 'static,
    action: Vec<Box<dyn LayoutItem>>,
    ring: impl Fn() -> FocusRing + 'static,
) -> Result<StyledContainer, LayoutError> {
    let stop = RowCell {
        row: row.clone(),
        part: RowPart::Action,
    };
    let cursor = {
        let (rows, stop) = (rows.clone(), stop.clone());
        move || rows.cells().shows_cursor(&stop).then(&ring)
    };
    let cell = StyledContainer::new(shape(), |_| RectStyle::default(), action)?
        .styled_by(shape)
        .keyboard_cursor(cursor)
        .role(Role::GridCell);
    let Some(control) = focus::controls_within(cell.layout_node()).first().copied() else {
        return Ok(cell);
    };
    rows.cells().built().track(stop, control);
    Ok(cell.on_press(move || {
        focus::perform(control, AccessAction::Activate);
    }))
}
