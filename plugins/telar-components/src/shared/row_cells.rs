//! What a list or a tree walked as a grid, once a row holds an action, shares with a table walked as one: the cells at a row's end, one for each control the caller set there, pressed from the grid's keyboard and reached through its cursor, the cells of each row the cursor may rest on, and the keys a grid keeps beyond its role's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use telar::{
    AlignItems, ChordModifiers, ConsumedKeys, Container, FocusRing, LayoutError, LayoutItem,
    LayoutStyle, Membership, RectStyle, RwSignal, StyledContainer, box_item, effect,
    focus::{self, AccessAction, FocusId, ReachedBy, Role},
    on_cleanup, signal, untrack,
};

use crate::shared::collection::{Collection, CollectionState, Ends, Entry, RowCell, RowPart};

/// A list or a tree whose rows are walked cell by cell, the state its cursor keeps.
pub(crate) trait CellRows<E: Entry>: 'static {
    /// The cursor, the selection and the built cells of the rows.
    fn cells(&self) -> &CollectionState<E, RowCell<E::Key>>;

    /// The cells each row built at its end.
    fn actions(&self) -> &ActionColumns<E>;
}

/// The controls of each row built of a grid of rows, by the row's key, in the order drawn: what tells which cells of a row the cursor may rest on, its content's while the row is not disabled and each of its action's controls while that is not.
pub(crate) struct ActionColumns<E: Entry> {
    acts: Box<dyn Fn(&E) -> bool>,
    built: RefCell<HashMap<E::Key, Rc<Vec<RwSignal<Option<FocusId>>>>>>,
}

impl<E: Entry + 'static> ActionColumns<E> {
    /// No row built yet, of rows each of which holds an action where `acts` says.
    pub(crate) fn new(acts: impl Fn(&E) -> bool + 'static) -> Rc<Self> {
        Rc::new(Self {
            acts: Box::new(acts),
            built: RefCell::default(),
        })
    }

    /// The cells of `entry` the cursor may rest on, in reading order: its content's while it is not disabled, then each control of its action that is not. A row not built yet is taken to hold as many controls as the widest row built, all of them available, until it is.
    pub(crate) fn stops(&self, entry: &E) -> Vec<RowPart> {
        if !entry.kind().is_stop() {
            return Vec::new();
        }
        let content = (!entry.disabled()).then_some(RowPart::Content);
        if !(self.acts)(entry) {
            return content.into_iter().collect();
        }
        let actions: Vec<RowPart> = match self.built.borrow().get(entry.key()) {
            Some(controls) => untrack(|| {
                controls
                    .iter()
                    .enumerate()
                    .filter(|(_, held)| held.peek().is_some_and(|id| !focus::is_disabled(id)))
                    .map(|(at, _)| RowPart::Action(at))
                    .collect()
            }),
            None => (0..self.widest()).map(RowPart::Action).collect(),
        };
        content.into_iter().chain(actions).collect()
    }

    fn widest(&self) -> usize {
        self.built
            .borrow()
            .values()
            .map(|controls| controls.len())
            .max()
            .unwrap_or(1)
    }

    /// Where on `entry` a cursor kept at `part` rests, as it does going up or down: the same cell; for an action's control it lacks or that is disabled, the nearest one of its action before it, else after it, else its content; `None` while it has no cell the cursor may rest on there, a disabled row reached in its content's column or a row with nothing to rest on at all.
    pub(crate) fn keeping(&self, entry: &E, part: RowPart) -> Option<RowPart> {
        let stops = self.stops(entry);
        match part {
            RowPart::Content => stops
                .contains(&RowPart::Content)
                .then_some(RowPart::Content),
            RowPart::Action(_) => {
                let actions = || {
                    stops
                        .iter()
                        .copied()
                        .filter(|stop| *stop != RowPart::Content)
                };
                actions()
                    .rfind(|stop| *stop <= part)
                    .or_else(|| actions().next())
                    .or_else(|| stops.first().copied())
            }
        }
    }

    /// What [`CollectionState::holding`] is handed: the cell of `entry` nearest `part`, or its content's when it has none the cursor may rest on.
    pub(crate) fn holds(&self, entry: &E, part: RowPart) -> RowPart {
        self.keeping(entry, part).unwrap_or_default()
    }

    /// Where Up or Down (`forward`) takes the cursor from the row at `at`, kept at `part`: the next row that has a cell there or near it, past those that have none, doing at either end what `ends` says, and the cell of it the cursor rests on.
    pub(crate) fn vertical(
        &self,
        entries: &Collection<E>,
        at: Option<usize>,
        part: RowPart,
        forward: bool,
        ends: Ends,
    ) -> Option<(usize, RowPart)> {
        let to = entries.step_where(at, forward, ends, &|i| {
            self.keeping(&entries[i], part).is_some()
        })?;
        Some((to, self.keeping(&entries[to], part)?))
    }

    /// Where Page Down (`forward`) or Page Up takes the cursor from the row at `at`, kept at `part`, as [`vertical`](Self::vertical) keeps it.
    pub(crate) fn paged(
        &self,
        state: &CollectionState<E, RowCell<E::Key>>,
        entries: &Collection<E>,
        at: Option<usize>,
        part: RowPart,
        forward: bool,
    ) -> Option<(usize, RowPart)> {
        let to = state.page_where(entries, at, forward, &|i| {
            self.keeping(&entries[i], part).is_some()
        })?;
        Some((to, self.keeping(&entries[to], part)?))
    }

    /// The first cell the cursor may rest on in the first row that has one (`last` false), or the last cell in the last row: what Ctrl or Command with Home and End reach.
    pub(crate) fn corner(&self, entries: &Collection<E>, last: bool) -> Option<(usize, RowPart)> {
        let from = match last {
            true => entries.len().checked_sub(1)?,
            false => 0,
        };
        let to = entries.nearest_where(from, !last, &|i| !self.stops(&entries[i]).is_empty())?;
        Some((to, self.edge(&entries[to], last)?))
    }

    /// The first cell of `entry` the cursor may rest on (`last` false), or its last: what Home and End reach.
    pub(crate) fn edge(&self, entry: &E, last: bool) -> Option<RowPart> {
        let stops = self.stops(entry);
        match last {
            true => stops.last().copied(),
            false => stops.first().copied(),
        }
    }

    /// The cell beside `part` in `entry` toward the end of the line (`forward`) or its start, while the row has one there.
    pub(crate) fn beside(&self, entry: &E, part: RowPart, forward: bool) -> Option<RowPart> {
        let stops = self.stops(entry);
        match forward {
            true => stops.into_iter().find(|stop| *stop > part),
            false => stops.into_iter().rfind(|stop| *stop < part),
        }
    }

    /// Where Right (`forward`) or Left takes the cursor from `part` of the row at `at`: the cell beside it in the row, else on into the first cell of the next row it may rest on, or back to the last of the one before, going round at either end.
    pub(crate) fn across(
        &self,
        entries: &Collection<E>,
        at: Option<usize>,
        part: RowPart,
        forward: bool,
    ) -> Option<(usize, RowPart)> {
        if let Some(i) = at
            && let Some(beside) = self.beside(&entries[i], part, forward)
        {
            return Some((i, beside));
        }
        let to = entries.step_where(at, forward, Ends::Wrap, &|i| {
            !self.stops(&entries[i]).is_empty()
        })?;
        Some((to, self.edge(&entries[to], !forward)?))
    }

    /// Records `controls` as those the row `key` built at its end, until the row is dropped, and moves the cursor resting there onto the nearest of them, for a row it reached before it was built.
    fn record(
        &self,
        state: &CollectionState<E, RowCell<E::Key>>,
        key: &E::Key,
        controls: Rc<Vec<RwSignal<Option<FocusId>>>>,
    ) where
        E::Key: Clone,
    {
        self.built
            .borrow_mut()
            .insert(key.clone(), Rc::clone(&controls));
        let Some(stop) = state.cursor().filter(|stop| stop.row == *key) else {
            return;
        };
        let entries = untrack(|| state.entries());
        if let Some(entry) = entries.iter().find(|entry| entry.key() == key) {
            let held = self.holds(entry, stop.part);
            if held != stop.part {
                state.put_cursor(&RowCell {
                    row: key.clone(),
                    part: held,
                });
            }
        }
    }

    fn dropped(&self, key: &E::Key, controls: &Rc<Vec<RwSignal<Option<FocusId>>>>) {
        let mut built = self.built.borrow_mut();
        if built.get(key).is_some_and(|now| Rc::ptr_eq(now, controls)) {
            built.remove(key);
        }
    }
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

/// The membership the `action` of a row of a grid is built with, which each control in it joins through [`PartMember`](crate::PartMember): it becomes a cell of the row, reached through the grid's cursor rather than as a Tab stop of its own.
#[derive(Clone, Membership)]
pub(crate) struct ActionCellContext(Rc<dyn ActionHost>);

/// The row whose action a control joined, as [`ActionCellContext`] reaches it.
trait ActionHost {
    /// Records the control whose focus id is written into `held` as one of the row's action, answering which claim it is.
    fn claim(&self, held: RwSignal<Option<FocusId>>) -> usize;

    /// Puts the grid's cursor on the cell of the control of claim `claim`, and the keyboard on the grid.
    fn reach(&self, claim: usize);

    /// The control of the row's action the grid's cursor rests on while it shows, as a focused control shows its ring.
    fn shown(&self) -> Option<FocusId>;
}

impl ActionCellContext {
    /// Makes the control whose focus id is written into `held` a cell of the row, answering how it is reached: through the grid's cursor, which a reader moving to it moves onto its cell.
    pub(crate) fn claim(&self, held: RwSignal<Option<FocusId>>) -> ReachedBy {
        let claim = self.0.claim(held);
        let host = Rc::clone(&self.0);
        ReachedBy::from(move || host.reach(claim))
    }

    /// Whether the grid's cursor rests on a control at or inside `node` while the keyboard is on the grid and shows: what a hint around that control shows for, as for a focused one.
    pub(crate) fn shows_cursor_within(&self, node: telar::NodeId) -> bool {
        self.0
            .shown()
            .is_some_and(|control| focus::controls_within(node).contains(&control))
    }
}

/// The action of the row `row` of `rows` while it is built: the controls that joined it, in the order they claimed, and each one's place among the cells once those are made.
struct RowActions<E: Entry, H> {
    rows: Rc<H>,
    row: E::Key,
    claimed: RefCell<Vec<RwSignal<Option<FocusId>>>>,
    placed: RwSignal<Vec<Option<usize>>>,
}

impl<E: Entry + 'static, H: CellRows<E>> RowActions<E, H> {
    fn stop(&self, at: usize) -> RowCell<E::Key> {
        RowCell {
            row: self.row.clone(),
            part: RowPart::Action(at),
        }
    }
}

impl<E: Entry + 'static, H: CellRows<E>> ActionHost for RowActions<E, H> {
    fn claim(&self, held: RwSignal<Option<FocusId>>) -> usize {
        let mut claimed = self.claimed.borrow_mut();
        claimed.push(held);
        claimed.len() - 1
    }

    fn reach(&self, claim: usize) {
        if let Some(Some(at)) = self.placed.peek_with(|placed| placed.get(claim).copied()) {
            self.rows.cells().reach(&self.stop(at));
        }
    }

    fn shown(&self) -> Option<FocusId> {
        let placed = self.placed.get();
        let claimed = self.claimed.borrow();
        placed.iter().zip(claimed.iter()).find_map(|(at, held)| {
            at.filter(|&at| self.rows.cells().shows_cursor(&self.stop(at)))
                .and_then(|_| held.get())
        })
    }
}

/// The cells at the end of the row `row` of `rows`: what `build` makes of the caller's action as members of the grid ([`ActionCellContext`]), each thing it builds a cell of its own laid out in a box `shape` says, and each control that joined a cell the cursor rests on in the order drawn. The cursor rests on that control, as a reader hears it by its own role and name, the cell named by it; `ring` is drawn round the cell while it does, and a press anywhere on the cell presses the control.
///
/// A thing built holding several controls is refused, since a cell gives the cursor one control to rest on.
pub(crate) fn action_cells<E: Entry + 'static, H: CellRows<E>>(
    rows: &Rc<H>,
    row: &E::Key,
    shape: impl Fn() -> LayoutStyle + 'static,
    build: impl FnOnce(ActionCellContext) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ring: impl Fn() -> FocusRing + Clone + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let host = Rc::new(RowActions {
        rows: Rc::clone(rows),
        row: row.clone(),
        claimed: RefCell::default(),
        placed: signal(Vec::new()),
    });
    let built = build(ActionCellContext(host.clone()))?;
    let claimed = host.claimed.borrow().clone();
    let mut placed = vec![None; claimed.len()];
    let mut controls = Vec::new();
    let mut cells = Vec::with_capacity(built.len());
    for item in built {
        let inside = focus::controls_within(item.layout_node());
        let joined: Vec<usize> = (0..claimed.len())
            .filter(|&claim| claimed[claim].peek().is_some_and(|id| inside.contains(&id)))
            .collect();
        if joined.len() > 1 {
            return Err(LayoutError::Engine(format!(
                "a row's `action` holds {} controls in one box, and each control of an action is a cell of its own the grid's cursor rests on: write each control straight in the `action` slot, side by side, rather than inside one box",
                joined.len()
            )));
        }
        let cell = StyledContainer::new(
            LayoutStyle::row().align_items(AlignItems::CENTER),
            |_| RectStyle::default(),
            vec![item],
        )?
        .role(Role::GridCell);
        let cell = match joined.first() {
            Some(&claim) => {
                let at = controls.len();
                placed[claim] = Some(at);
                let held = claimed[claim];
                controls.push(held);
                pressed_cell(rows, host.stop(at), held, cell, ring.clone())
            }
            None => cell,
        };
        cells.push(box_item(cell));
    }
    host.placed.set(placed);
    let controls = Rc::new(controls);
    let actions = Rc::clone(rows);
    actions
        .actions()
        .record(rows.cells(), row, Rc::clone(&controls));
    let key = row.clone();
    on_cleanup(move || actions.actions().dropped(&key, &controls));
    let region = Container::new(shape(), cells)?.styled_by(shape);
    Ok(box_item(region))
}

/// `cell` as the cell `stop` of the control whose focus id `held` holds: the control the cursor resting there points a reader at, followed to a new id when it is built again, with `ring` drawn round the cell while the cursor shows there and a press anywhere on it pressing the control.
fn pressed_cell<E: Entry + 'static, H: CellRows<E>>(
    rows: &Rc<H>,
    stop: RowCell<E::Key>,
    held: RwSignal<Option<FocusId>>,
    cell: StyledContainer,
    ring: impl Fn() -> FocusRing + 'static,
) -> StyledContainer {
    let built = rows.cells().built();
    let tracked = stop.clone();
    effect(move || {
        if let Some(control) = held.get() {
            built.track(tracked.clone(), control);
        }
    });
    let cursor = {
        let rows = Rc::clone(rows);
        move || rows.cells().shows_cursor(&stop).then(&ring)
    };
    cell.keyboard_cursor(cursor).on_press(move || {
        if let Some(control) = held.peek() {
            focus::perform(control, AccessAction::Activate);
        }
    })
}
