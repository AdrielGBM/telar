//! What a list or a tree walked as a grid, once a row holds an action, shares with a table walked as one: the cells at a row's end, one for each control the caller set there, pressed from the grid's keyboard and reached through its cursor or entered to work a control that keeps the keyboard, the cells of each row the cursor may rest on, and the keys a grid keeps beyond its role's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use telar::{
    AlignItems, Children, ChordModifiers, ConsumedKeys, Container, Handler, Key, LayoutError,
    LayoutItem, LayoutStyle, Membership, NamedKey, NodeId, OwnerCell, Reactive, RectStyle,
    RwSignal, StyledContainer, box_item, dispose_owner, effect,
    focus::{self, AccessAction, FocusId, ReachedBy, Role},
    on_cleanup, owner_scope, signal, untrack,
};

use crate::shared::collection::{Collection, CollectionState, Ends, Entry, RowCell, RowPart, Stop};
use crate::shared::rows::RowKey;

/// What the arrow along a row does in a grid whose rows open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AcrossRow {
    /// Opens the row, the cursor staying on its first cell.
    Open,
    /// Shuts it.
    Shut,
    /// Goes to the cell beside.
    Step,
    /// Goes up to the row it is inside.
    Climb,
}

/// What the arrow `onward`, toward where a line reads on, or back does from a cell of a row that is `open` or not, `None` for one that does not open: on the `first` cell, where the row's mark stands, it opens a shut row and shuts an open one before it goes anywhere.
pub(crate) fn across_row(onward: bool, first: bool, open: Option<bool>) -> AcrossRow {
    match (onward, first, open) {
        (true, true, Some(false)) => AcrossRow::Open,
        (false, true, Some(true)) => AcrossRow::Shut,
        (false, true, _) => AcrossRow::Climb,
        (true, _, _) | (false, false, _) => AcrossRow::Step,
    }
}

/// A list or a tree whose rows are walked cell by cell, the state its cursor keeps.
pub(crate) trait CellRows<E: Entry>: Copy + 'static {
    /// The cursor, the selection and the built cells of the rows.
    fn cells(&self) -> CollectionState<E, RowCell<E::Key>>;

    /// The cells each row built at its end.
    fn actions(&self) -> ActionColumns<E>;
}

/// A cell of a row's action the cursor rests on: the control a reader is pointed at while it does, and, for a cell holding controls that keep the keyboard of their own, the box entered to work them.
#[derive(Clone, Copy)]
pub(crate) struct ActionCell {
    control: RwSignal<Option<FocusId>>,
    entered: Option<NodeId>,
}

impl ActionCell {
    /// Whether the cursor may rest on the cell now: its control is not disabled, or, for a cell entered, one of the controls inside it is in reach.
    fn available(&self) -> bool {
        match self.entered {
            Some(node) => focus::entry_of(node).is_some(),
            None => self
                .control
                .peek()
                .is_some_and(|id| !focus::is_disabled(id)),
        }
    }

    /// What a press on the cell does: presses its control, or hands the keyboard in to those worked with it.
    pub(crate) fn press(&self) {
        match (self.entered, self.control.peek()) {
            (Some(node), _) => {
                focus::enter(node);
            }
            (None, Some(control)) => {
                focus::perform(control, AccessAction::Activate);
            }
            (None, None) => {}
        }
    }

    /// What `key` does with the cursor on the cell, answering whether the cell took it: Enter and Space press the control of a cell the grid presses, Space only while no search typed takes it (`searching`); on a cell entered to work its controls, Enter and F2 hand the keyboard in and Space does nothing.
    fn act(&self, key: &Key, searching: bool) -> bool {
        let Key::Named(named) = key else {
            return false;
        };
        match (self.entered, named) {
            (Some(node), NamedKey::Enter | NamedKey::F2) => {
                focus::enter(node);
                true
            }
            (Some(_), NamedKey::Space) => !searching,
            (None, NamedKey::Enter | NamedKey::Space) => {
                if *named == NamedKey::Space && searching {
                    return false;
                }
                let pressing = match named {
                    NamedKey::Enter => ConsumedKeys::ENTER,
                    _ => ConsumedKeys::SPACE,
                };
                if let Some(control) = self.control.peek() {
                    focus::press_with_key(control, pressing);
                }
                true
            }
            _ => false,
        }
    }

    /// The keys the cell keeps on top of the grid's with the cursor on it: F2, on a cell entered to work its controls.
    fn kept(&self) -> ConsumedKeys {
        match self.entered {
            Some(_) => ConsumedKeys::function_key(2),
            None => ConsumedKeys::EMPTY,
        }
    }
}

/// The cells of a table walked as a grid that hold controls, by where they stand, while they are built.
pub(crate) struct HeldControls<C: 'static>(RwSignal<HashMap<C, ActionCell>>);

impl<C: 'static> Clone for HeldControls<C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: 'static> Copy for HeldControls<C> {}

impl<C: RowKey> HeldControls<C> {
    pub(crate) fn new() -> Self {
        Self(signal(HashMap::new()))
    }

    /// The controls of the cell the cursor rests `on`, if it holds any.
    pub(crate) fn at(&self, on: Option<&C>) -> Option<ActionCell> {
        self.0.with(|held| held.get(on?).copied())
    }

    /// Whether the cell the cursor rests `on` holds a control, and took `key`.
    pub(crate) fn act(&self, on: Option<&C>, key: &Key) -> bool {
        untrack(|| self.at(on)).is_some_and(|cell| cell.act(key, false))
    }

    /// The keys the cell the cursor rests `on` keeps on top of the grid's.
    pub(crate) fn kept(&self, on: Option<&C>) -> ConsumedKeys {
        self.at(on).map_or(ConsumedKeys::EMPTY, |cell| cell.kept())
    }

    fn record(self, stop: C, cell: ActionCell) {
        self.0.update(|held| {
            held.insert(stop.clone(), cell);
        });
        on_cleanup(move || {
            self.0.update(|held| {
                held.remove(&stop);
            });
        });
    }
}

/// What a cell of a table walked as a grid draws of the caller's, and the controls it holds.
pub(crate) struct CellContent {
    pub(crate) drawn: Children,
    pub(crate) controls: Option<ActionCell>,
}

/// Builds `content` in the cell `stop` of a table walked as the grid of `rows`, none of whose controls is a Tab stop: one that joined the grid ([`ActionCellContext`]) is pressed from it, the cursor resting on the control itself, and one that keeps the keyboard, or several of any kind, are worked once the cell is entered. Recorded in `held` while the cell stands.
pub(crate) fn cell_content<E: Entry + 'static, C: Stop<E::Key>>(
    rows: CollectionState<E, C>,
    held: HeldControls<C>,
    stop: &C,
    content: &Children,
) -> Result<CellContent, LayoutError> {
    let drawn_in = signal(None::<NodeId>);
    let joined = {
        let (reached, rested_on) = (stop.clone(), stop.clone());
        ActionCellContext {
            claimed: OwnerCell::new(Vec::new()),
            reach: Handler::from(move |_: usize| rows.reach(&reached)),
            shown: Reactive::of(move || {
                let node = drawn_in.get();
                node.filter(|_| rows.shows_cursor(&rested_on))
            }),
        }
    };
    let scope = owner_scope();
    let built = content.build_with_membership(joined)?;
    let owner = scope.id();
    drop(scope);
    let claimed = joined.claimed.get();
    let inside = || {
        built
            .iter()
            .flat_map(|item| focus::controls_within(item.layout_node()))
    };
    let keeps = inside().any(focus::takes_focus);
    let cell = match (claimed.as_slice(), keeps) {
        ([], false) => return Ok(drawing(built, None)),
        ([control], false) => {
            drawn_in.set(built.first().map(|item| item.layout_node()));
            rows.built().track(stop.clone(), *control);
            cursor_drawn_by(rows, stop.clone(), *control);
            let cell = ActionCell {
                control: *control,
                entered: None,
            };
            held.record(stop.clone(), cell);
            return Ok(drawing(built, Some(cell)));
        }
        ([], true) => built,
        // Built again as they are anywhere else, since the grid has one cursor to rest on them with.
        _ => {
            drop(built);
            dispose_owner(owner);
            content.build()?
        }
    };
    let style = LayoutStyle::row()
        .align(AlignItems::CENTER)
        .grow(1.0)
        .min_width(0.0);
    let entered = StyledContainer::new(style, |_| RectStyle::default(), cell)?;
    let control = signal(None);
    let cell = ActionCell {
        control,
        entered: Some(entered.layout_node()),
    };
    held.record(stop.clone(), cell);
    let entered = entered_by(rows, stop.clone(), control, entered);
    Ok(drawing(vec![box_item(entered)], Some(cell)))
}

/// `built`, drawn where the cell places it.
fn drawing(built: Vec<Box<dyn LayoutItem>>, controls: Option<ActionCell>) -> CellContent {
    let built = RefCell::new(Some(built));
    CellContent {
        drawn: Children::new(move || Ok(built.take().unwrap_or_default())),
        controls,
    }
}

/// The cells of each row built of a grid of rows, by the row's key, in the order drawn: what tells which cells of a row the cursor may rest on, its content's while the row is not disabled and each of its action's while that is available, and what Enter does on each.
pub(crate) struct ActionColumns<E: Entry + 'static> {
    acts: OwnerCell<Rc<dyn Fn(&E) -> bool>>,
    built: OwnerCell<BuiltCells<E>>,
}

type BuiltCells<E> = HashMap<<E as Entry>::Key, Rc<Vec<ActionCell>>>;

impl<E: Entry + 'static> Clone for ActionColumns<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E: Entry + 'static> Copy for ActionColumns<E> {}

impl<E: Entry + 'static> ActionColumns<E> {
    /// No row built yet, of rows each of which holds an action where `acts` says.
    pub(crate) fn new(acts: impl Fn(&E) -> bool + 'static) -> Self {
        Self {
            acts: OwnerCell::new(Rc::new(acts)),
            built: OwnerCell::new(HashMap::new()),
        }
    }

    /// The cells of `entry` the cursor may rest on, in reading order: its content's while it is not disabled, then each cell of its action that is available. A row not built yet is taken to hold as many cells as the widest row built, all of them available, until it is.
    pub(crate) fn stops(&self, entry: &E) -> Vec<RowPart> {
        if !entry.kind().is_stop() {
            return Vec::new();
        }
        let content = (!entry.disabled()).then_some(RowPart::Content);
        if !self.acts.get()(entry) {
            return content.into_iter().collect();
        }
        let built = self.built.with(|built| built.get(entry.key()).cloned());
        let actions: Vec<RowPart> = match built {
            Some(cells) => untrack(|| {
                cells
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| cell.available())
                    .map(|(at, _)| RowPart::Action(at))
                    .collect()
            }),
            None => (0..self.widest()).map(RowPart::Action).collect(),
        };
        content.into_iter().chain(actions).collect()
    }

    fn widest(&self) -> usize {
        self.built
            .with(|built| built.values().map(|controls| controls.len()).max())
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
        state: CollectionState<E, RowCell<E::Key>>,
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

    /// The cell of a row's action the cursor rests on in `state`, while its row is built.
    fn cursor_cell(&self, state: CollectionState<E, RowCell<E::Key>>) -> Option<ActionCell> {
        let stop = state.cursor()?;
        let RowPart::Action(at) = stop.part else {
            return None;
        };
        self.built
            .with(|built| built.get(&stop.row)?.get(at).copied())
    }

    /// What a key does on the cell of a row's action the cursor rests on in `state`, answering whether the cell took it: Enter and Space press the control of a cell the grid presses, Space only while no search typed takes it (`searching`); Enter and F2 hand the keyboard into a cell entered to work the controls inside it, which Space leaves alone.
    pub(crate) fn act(
        &self,
        state: CollectionState<E, RowCell<E::Key>>,
        key: &Key,
        searching: bool,
    ) -> bool {
        let Some(cell) = self.cursor_cell(state) else {
            return false;
        };
        cell.act(key, searching)
    }

    /// The keys the cell the cursor rests on in `state` keeps on top of the grid's: F2, on a cell entered to work its controls.
    pub(crate) fn kept(&self, state: CollectionState<E, RowCell<E::Key>>) -> ConsumedKeys {
        self.cursor_cell(state)
            .map_or(ConsumedKeys::EMPTY, |cell| cell.kept())
    }

    /// Records `cells` as those the row `key` built at its end, until the row is dropped, and moves the cursor resting there onto the nearest of them, for a row it reached before it was built.
    fn record(
        &self,
        state: CollectionState<E, RowCell<E::Key>>,
        key: &E::Key,
        cells: Rc<Vec<ActionCell>>,
    ) where
        E::Key: Clone,
    {
        self.built.update(|built| {
            built.insert(key.clone(), cells);
        });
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

    fn dropped(&self, key: &E::Key, cells: &Rc<Vec<ActionCell>>) {
        self.built.update(|built| {
            if built.get(key).is_some_and(|now| Rc::ptr_eq(now, cells)) {
                built.remove(key);
            }
        });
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
#[derive(Clone, Copy, Membership)]
pub(crate) struct ActionCellContext {
    /// The controls that joined it, in the order they claimed, by the signal each writes its focus id into.
    claimed: OwnerCell<Vec<RwSignal<Option<FocusId>>>>,
    /// Puts the grid's cursor on the cell of the control of a claim, and the keyboard on the grid.
    reach: Handler<fn(usize)>,
    /// The cell of the row's action the grid's cursor rests on while it shows, as a focused control shows its ring.
    shown: Reactive<Option<NodeId>>,
}

impl ActionCellContext {
    /// Makes the control whose focus id is written into `held` a cell of the row, answering how it is reached: through the grid's cursor, which a reader moving to it moves onto its cell.
    pub(crate) fn claim(&self, held: RwSignal<Option<FocusId>>) -> ReachedBy {
        let claim = self.claimed.with(Vec::len);
        self.claimed.update(|claimed| claimed.push(held));
        let reach = self.reach;
        ReachedBy::from(move || reach.run(claim))
    }

    /// Whether the grid's cursor rests on the cell of a control at or inside `node` while the keyboard is on the grid and shows: what a hint around that control shows for, as for a focused one.
    pub(crate) fn shows_cursor_within(&self, node: NodeId) -> bool {
        self.shown.get().is_some_and(|cell| {
            let inside = focus::controls_within(node);
            focus::controls_within(cell)
                .iter()
                .any(|control| inside.contains(control))
        })
    }
}

/// What one thing the caller's action built holds, which says what cell it makes.
enum Held {
    /// No control: a cell the cursor passes over.
    Nothing,
    /// One control that joined the grid, pressed from its keyboard: the claim it made.
    Pressed(usize),
    /// Controls that keep the keyboard of their own, worked once the cell is entered.
    Kept,
}

/// The cells at the end of the row `row` of `rows`: what `build` makes of the caller's action as members of the grid ([`ActionCellContext`]), each thing it builds a cell of its own laid out in a box `shape` says, the cursor resting on each cell holding a control in the order drawn, which the control the cell presses or would enter draws as its own focus ring while it does.
///
/// A cell holding a control that joined the grid is pressed from its keyboard: the cursor rests on that control, as a reader hears it by its own role and name, the cell named by it, and a press anywhere on the cell presses the control. A cell holding controls that keep the keyboard of their own, a field, a slider, a select, is entered: the cursor points a reader at the control the keyboard would enter at, Enter and F2 hand it the keyboard, as a press on the cell does, Escape hands it back to the grid with the cursor on the cell, and the cell's controls are no Tab stops while the keyboard is outside it.
///
/// A thing built holding several controls that joined the grid is refused, as is one holding such a control beside one that keeps the keyboard, since a cell gives the cursor one control to rest on.
pub(crate) fn action_cells<E: Entry + 'static, H: CellRows<E>>(
    rows: H,
    row: &E::Key,
    shape: impl Fn() -> LayoutStyle + 'static,
    build: impl FnOnce(ActionCellContext) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let placed_at: RwSignal<Vec<Option<usize>>> = signal(Vec::new());
    let cells_drawn: RwSignal<Vec<NodeId>> = signal(Vec::new());
    let stop = {
        let row = row.clone();
        move |at: usize| RowCell {
            row: row.clone(),
            part: RowPart::Action(at),
        }
    };
    let reached = stop.clone();
    let rested_on = stop.clone();
    let joined = ActionCellContext {
        claimed: OwnerCell::new(Vec::new()),
        reach: Handler::from(move |claim: usize| {
            if let Some(Some(at)) = placed_at.peek_with(|placed| placed.get(claim).copied()) {
                rows.cells().reach(&reached(at));
            }
        }),
        shown: Reactive::of(move || {
            cells_drawn
                .get()
                .into_iter()
                .enumerate()
                .find_map(|(at, cell)| rows.cells().shows_cursor(&rested_on(at)).then_some(cell))
        }),
    };
    let built = build(joined)?;
    let claimed = joined.claimed.get();
    let mut placed = vec![None; claimed.len()];
    let mut stops = Vec::new();
    let mut nodes = Vec::new();
    let mut cells = Vec::with_capacity(built.len());
    for item in built {
        let held = held_by(&*item, &claimed)?;
        let cell = StyledContainer::new(
            LayoutStyle::row().align(AlignItems::CENTER),
            |_| RectStyle::default(),
            vec![item],
        )?
        .role(Role::GridCell);
        let at = stops.len();
        let cell = match held {
            Held::Nothing => cell,
            Held::Pressed(claim) => {
                placed[claim] = Some(at);
                let control = claimed[claim];
                stops.push(ActionCell {
                    control,
                    entered: None,
                });
                nodes.push(cell.layout_node());
                pressed_cell(rows.cells(), stop(at), control, cell)
            }
            Held::Kept => {
                let control = signal(None);
                stops.push(ActionCell {
                    control,
                    entered: Some(cell.layout_node()),
                });
                nodes.push(cell.layout_node());
                let node = cell.layout_node();
                entered_by(rows.cells(), stop(at), control, cell).on_press(move |_| {
                    focus::enter(node);
                })
            }
        };
        cells.push(box_item(cell));
    }
    placed_at.set(placed);
    cells_drawn.set(nodes);
    let stops = Rc::new(stops);
    let actions = rows.actions();
    actions.record(rows.cells(), row, Rc::clone(&stops));
    let key = row.clone();
    on_cleanup(move || actions.dropped(&key, &stops));
    let region = Container::new(shape(), cells)?.styled_by(shape);
    Ok(box_item(region))
}

/// What `item`, one thing the caller's action built, holds of the controls the row's action `claimed` and of controls that keep the keyboard of their own, refused where it holds more than a cell can give the cursor to rest on.
fn held_by(
    item: &dyn LayoutItem,
    claimed: &[RwSignal<Option<FocusId>>],
) -> Result<Held, LayoutError> {
    let inside = focus::controls_within(item.layout_node());
    let joined: Vec<usize> = (0..claimed.len())
        .filter(|&claim| claimed[claim].peek().is_some_and(|id| inside.contains(&id)))
        .collect();
    let keeps = inside.iter().any(|&id| focus::takes_focus(id));
    match (joined.as_slice(), keeps) {
        ([], false) => Ok(Held::Nothing),
        ([], true) => Ok(Held::Kept),
        ([claim], false) => Ok(Held::Pressed(*claim)),
        ([_], true) => Err(LayoutError::Engine(
            "a row's `action` holds a control the grid presses and one that keeps the keyboard in one box, and each control of an action is a cell of its own the grid's cursor rests on: write each control straight in the `action` slot, side by side, rather than inside one box".to_string(),
        )),
        (joined, _) => Err(LayoutError::Engine(format!(
            "a row's `action` holds {} controls in one box, and each control of an action is a cell of its own the grid's cursor rests on: write each control straight in the `action` slot, side by side, rather than inside one box",
            joined.len()
        ))),
    }
}

/// `cell` as the cell `stop` of the control whose focus id `held` holds: the control the cursor resting there points a reader at and draws as its own focus ring, followed to a new id when it is built again, a press anywhere on the cell pressing the control.
fn pressed_cell<E: Entry + 'static, C: Stop<E::Key>>(
    rows: CollectionState<E, C>,
    stop: C,
    held: RwSignal<Option<FocusId>>,
    cell: StyledContainer,
) -> StyledContainer {
    rows.built().track(stop.clone(), held);
    cursor_drawn_by(rows, stop, held);
    cell.on_press(move |_| {
        if let Some(control) = held.peek() {
            focus::perform(control, AccessAction::Activate);
        }
    })
}

/// `cell` as the cell `stop` entered to work the controls inside it ([`StyledContainer::entered`]): the control the keyboard would enter it at, which `entry` follows, is what the cursor resting there points a reader at and draws as its own focus ring; a press on the cell that no control inside takes hands that control the keyboard, the keyboard arriving inside by any way puts the cursor on the cell, and leaving hands the keyboard back to the grid with the cursor there.
fn entered_by<E: Entry + 'static, C: Stop<E::Key>>(
    rows: CollectionState<E, C>,
    stop: C,
    entry: RwSignal<Option<FocusId>>,
    cell: StyledContainer,
) -> StyledContainer {
    let node = cell.layout_node();
    rows.built().track(stop.clone(), entry);
    effect(move || {
        let now = focus::entry_of(node);
        if let Some(control) = now {
            focus::use_node_of(control);
        }
        if entry.peek() != now {
            entry.set(now);
        }
    });
    let arrived = {
        let stop = stop.clone();
        move || {
            if focus::holds_focus_within(node) && !untrack(|| rows.is_cursor(&stop)) {
                rows.put_cursor(&stop);
            }
        }
    };
    effect(arrived);
    let leave = {
        let stop = stop.clone();
        move || rows.reach(&stop)
    };
    cursor_drawn_by(rows, stop, entry);
    cell.on_leave(leave)
}

/// Shows the grid's cursor on the control `control` holds while it rests on `stop` and shows, which that control draws as its own focus ring.
fn cursor_drawn_by<E: Entry + 'static, C: Stop<E::Key>>(
    rows: CollectionState<E, C>,
    stop: C,
    control: RwSignal<Option<FocusId>>,
) {
    focus::show_cursor_on(control, move || rows.shows_cursor(&stop));
}
