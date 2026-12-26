//! Transparent reactive regions inside a container.
//!
//! A container's children are a sequence of [`ChildSlot`]s, each either a fixed widget or a reactive *fragment* — a keyed, reconciling region that has **no box of its own**. A fragment reconciles its items directly into the *host container's* layout node, so the items are real siblings of the static children: they inherit the host's flex direction, gap and alignment, resolved at layout time (like the web's transparent `array.map(...)`, which Taffy can't express via `display:contents`). This is what makes a reactive `for`/`if` flow horizontally inside a `row` without a wrapper imposing a column axis.
//!
//! Reconciliation reuses the host node via [`set_children`] (which replaces all of a node's children in order), re-flattening every slot on each change — so several fragments and static siblings interleave correctly. Compare [`crate::reactive_list::ReactiveList`], which is the boxed, standalone variant.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::Event;
use reactive_core::{ReadSignal, RwSignal, effect, reads_state, signal};
use ui_tree::{EventResult, RenderNode};

use crate::context::{container_is_row, set_children, set_leading_margin};
use crate::keyed_values::{KeyedValues, RowItem};
use crate::layout_item::{BuildPass, Child, LayoutItem, dispose_child, make_child};
use crate::pointer::dispatch_container_event;
use crate::presence::{Departure, watch_exits};
use crate::row_keys::{Occurrences, hash_key, index_by_key};
use crate::serial::Serial;

/// One child position in a container: a fixed widget, or a reactive fragment (built lazily once the host node exists). Produced by [`ChildSlot::stat`] / [`fragment`] / [`fragment_positional`] / [`branches`].
pub enum ChildSlot {
    /// A widget built once, up front.
    Static(Box<dyn LayoutItem>),
    /// A reactive region whose children are built lazily and rebuilt as their source changes.
    Dynamic(FragmentSpec),
}

impl ChildSlot {
    /// A fixed widget slot — the transpiler's `Slot::stat(box_item(x))` for a static child of a container that also holds a reactive region.
    pub fn stat(item: Box<dyn LayoutItem>) -> Self {
        ChildSlot::Static(item)
    }
}

impl From<Box<dyn LayoutItem>> for ChildSlot {
    fn from(item: Box<dyn LayoutItem>) -> Self {
        ChildSlot::Static(item)
    }
}

/// What one branch of a view's `if`, `match` or `for` built, as the one item a reconciled region holds for it: the widget itself when the branch built one, so its parent lays it out as it would have laid out the widget; otherwise a box laid out by `style` holding them all.
pub fn branch_cell(
    style: LayoutStyle,
    children: Vec<impl Into<ChildSlot>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let mut slots: Vec<ChildSlot> = children.into_iter().map(Into::into).collect();
    if let [ChildSlot::Static(_)] = slots.as_slice()
        && let Some(ChildSlot::Static(item)) = slots.pop()
    {
        return Ok(item);
    }
    let fixed: Option<Vec<Box<dyn LayoutItem>>> = slots
        .iter()
        .all(|slot| matches!(slot, ChildSlot::Static(_)))
        .then(|| {
            slots
                .drain(..)
                .filter_map(|slot| match slot {
                    ChildSlot::Static(item) => Some(item),
                    ChildSlot::Dynamic(_) => None,
                })
                .collect()
        });
    Ok(match fixed {
        Some(items) => crate::layout_item::box_item(crate::Container::new(style, items)?),
        None => crate::layout_item::box_item(crate::Container::from_slots(style, slots)?),
    })
}

/// A generic-erased reactive region. Captures `source`/`key`/`build` behind one closure that, given the shared host state and this slot's index, wires the reconcile effect. Erasing here keeps [`HostState`] non-generic (a container can hold fragments over different item types). `gap` is the per-item spacing (`0.0` = none), applied as a main-axis leading margin so the region stays transparent.
pub struct FragmentSpec {
    install: Box<dyn FnOnce(Rc<RefCell<HostState>>, usize)>,
    gap: f32,
    outgoing: Outgoing,
}

/// A keyed reactive region, `for item in $items key <expr>`: `build` is handed a signal of its item, so an item that keeps its key keeps its widget and follows what it now carries, as a row of a [`ReactiveList`](crate::reactive_list::ReactiveList) does. `gap` is laid out as a main-axis leading margin between consecutive items (see `reconcile_slot`), so the region still flows transparently in the host's direction (horizontal in a `row`) instead of becoming a boxed list; pass `0.0` for none.
pub fn fragment<Item, Key, S, K, B>(source: S, key: K, build: B, gap: f32) -> ChildSlot
where
    Key: Hash + 'static,
    Item: RowItem,
    S: Fn() -> Vec<Item> + 'static,
    K: Fn(&Item) -> Key + 'static,
    B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
{
    make_held_fragment(
        source,
        move |item: &Item, _idx: usize| hash_key(&key(item)),
        build,
        gap,
    )
}

/// A keyless reactive region, `for item in $items`: a [`fragment`] whose key is the item's index, so the item at a position keeps its widget and its signal follows whatever now sits there, through an append, a reorder or an edit in place alike. `gap` as in [`fragment`].
pub fn fragment_positional<Item, S, B>(source: S, build: B, gap: f32) -> ChildSlot
where
    Item: RowItem,
    S: Fn() -> Vec<Item> + 'static,
    B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
{
    make_held_fragment(source, |_item: &Item, idx: usize| idx as u64, build, gap)
}

/// What becomes of the children of a region it no longer holds.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Outgoing {
    /// They stay beside what replaces them until the exits their boxes have are over.
    #[default]
    PlayingTheirExits,
    /// They are taken out as what replaces them comes in.
    AtOnce,
}

/// A region of a view that holds one branch at a time, of an `if`, a `match` or a `for` built as a whole: `source` answers which one it is now, and what that branch holds of what it read, and `build` is handed a signal of the second. A branch is built again only when it is another, and one that stays, or that is on its way out when it is asked for again, follows what it now holds.
///
/// Its children are spliced into the host as siblings of its own children, so they take its direction and gap as the same children written in place would. A branch holding a region of its own is laid out inside one box in the host's direction, since a region can only reconcile into a host's node.
pub(crate) fn fragment_branches<Which, Held, S, B>(
    outgoing: Outgoing,
    source: S,
    build: B,
) -> ChildSlot
where
    Which: Hash + 'static,
    Held: RowItem,
    S: Fn() -> (Which, Held) + 'static,
    B: Fn(ReadSignal<Held>) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
{
    let values = KeyedValues::new();
    let held = values.clone();
    make_fragment(
        move || vec![source()],
        |(which, _): &(Which, Held), _| hash_key(which),
        move |(_, value), key, host_is_row| siblings(build(held.hold(value, key))?, host_is_row),
        move |(_, value), key| values.sync(value, key),
        0.0,
        outgoing,
    )
}

/// The branch of an `if`, a `match` or a `for` that `source` says stands where a view writes it, as the slots of the container around it: the slots `build` makes, where `source` reads no state and so never answers another, else the one region holding them, built again as `source` answers another branch.
pub fn branches<Which, Held>(
    source: impl Fn() -> (Which, Held) + 'static,
    build: impl Fn(ReadSignal<Held>) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
) -> Result<Vec<ChildSlot>, LayoutError>
where
    Which: Hash + 'static,
    Held: RowItem,
{
    branches_leaving(Outgoing::PlayingTheirExits, source, build)
}

/// [`branches`] that stand in for one another, `match … swap`: the one that goes is taken out at once, without playing its exit, while the one that comes still plays its entrance.
pub fn swapped_branches<Which, Held>(
    source: impl Fn() -> (Which, Held) + 'static,
    build: impl Fn(ReadSignal<Held>) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
) -> Result<Vec<ChildSlot>, LayoutError>
where
    Which: Hash + 'static,
    Held: RowItem,
{
    branches_leaving(Outgoing::AtOnce, source, build)
}

fn branches_leaving<Which, Held>(
    outgoing: Outgoing,
    source: impl Fn() -> (Which, Held) + 'static,
    build: impl Fn(ReadSignal<Held>) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
) -> Result<Vec<ChildSlot>, LayoutError>
where
    Which: Hash + 'static,
    Held: RowItem,
{
    match reads_state(&source) {
        (_, true) => Ok(vec![fragment_branches(outgoing, source, build)]),
        ((_, held), false) => build(signal(held).read_only()),
    }
}

/// [`branches`] for a holder that takes items rather than slots, a `lazy` or an `overlay`: a region stands in a box of its own, laid out by `style`.
pub fn boxed_branches<Which, Held>(
    style: LayoutStyle,
    source: impl Fn() -> (Which, Held) + 'static,
    build: impl Fn(ReadSignal<Held>) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>
where
    Which: Hash + 'static,
    Held: RowItem,
{
    boxed(style, branches(source, build)?)
}

/// [`boxed_branches`] whose branches stand in for one another, as those of [`swapped_branches`] do.
pub fn boxed_swapped_branches<Which, Held>(
    style: LayoutStyle,
    source: impl Fn() -> (Which, Held) + 'static,
    build: impl Fn(ReadSignal<Held>) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>
where
    Which: Hash + 'static,
    Held: RowItem,
{
    boxed(style, swapped_branches(source, build)?)
}

fn boxed(
    style: LayoutStyle,
    slots: Vec<ChildSlot>,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    slots
        .into_iter()
        .map(|slot| branch_cell(style.clone(), vec![slot]))
        .collect()
}

/// `slots` as the widgets a host holds side by side: themselves when every one is fixed, else one box around them laid out the way the host is.
fn siblings(
    slots: Vec<ChildSlot>,
    host_is_row: bool,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    if slots
        .iter()
        .all(|slot| matches!(slot, ChildSlot::Static(_)))
    {
        return Ok(slots
            .into_iter()
            .filter_map(|slot| match slot {
                ChildSlot::Static(item) => Some(item),
                ChildSlot::Dynamic(_) => None,
            })
            .collect());
    }
    let style = match host_is_row {
        true => LayoutStyle::new().flex_row(),
        false => LayoutStyle::new().flex_column(),
    };
    Ok(vec![crate::layout_item::box_item(
        crate::Container::from_slots(style, slots)?,
    )])
}

fn make_held_fragment<Item, S, KeyFn, B>(source: S, keyer: KeyFn, build: B, gap: f32) -> ChildSlot
where
    Item: RowItem,
    S: Fn() -> Vec<Item> + 'static,
    KeyFn: Fn(&Item, usize) -> u64 + 'static,
    B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
{
    let values = KeyedValues::new();
    let held = values.clone();
    make_fragment(
        source,
        keyer,
        move |item, k, _| Ok(vec![build(held.hold(item, k))?]),
        move |item, k| values.sync(item, k),
        gap,
        Outgoing::PlayingTheirExits,
    )
}

fn make_fragment<Item, S, B, KeyFn, Sync>(
    source: S,
    keyer: KeyFn,
    build: B,
    sync: Sync,
    gap: f32,
    outgoing: Outgoing,
) -> ChildSlot
where
    Item: 'static,
    S: Fn() -> Vec<Item> + 'static,
    B: Fn(Item, u64, bool) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + 'static,
    KeyFn: Fn(&Item, usize) -> u64 + 'static,
    Sync: Fn(&Item, u64) + 'static,
{
    let install = Box::new(move |state: Rc<RefCell<HostState>>, index: usize| {
        let started = signal(0u64);
        let watched = Rc::clone(&state);
        let removed = Rc::clone(&state);
        watch_exits(
            move || {
                started.get();
                let st = watched.borrow();
                dyn_slot(&st, index)
                    .branches
                    .iter()
                    .filter(|branch| branch.departure.is_leaving_now())
                    .map(|branch| (branch.key, branch.departure.clone()))
                    .collect()
            },
            move |done| drop_departed(&removed, index, &done),
        );
        let serial = Serial::new();
        let initial = Cell::new(true);
        effect(move || {
            let items = source();
            let entering = !initial.replace(false);
            serial.run(items, |items| {
                reconcile_slot(
                    &state, index, items, entering, started, &keyer, &build, &sync,
                )
            });
        });
    });
    ChildSlot::Dynamic(FragmentSpec {
        install,
        gap,
        outgoing,
    })
}

/// What one key built: a group of siblings, kept and let go together, and the exits it waits on as it goes.
#[derive(Clone)]
struct Branch {
    key: u64,
    children: Vec<Child>,
    departure: Departure,
}

/// The reconciled branches of one dynamic slot, in order, those still playing their exits included (mirrors `ReactiveList`'s `ListState`). `gap` (px) is spaced between consecutive items as a main-axis leading margin — `left` when `is_row`, else `top`; both are captured once from the host when the slot is built (`0.0` gap = no margin work).
#[derive(Default)]
struct DynState {
    branches: Vec<Branch>,
    gap: f32,
    is_row: bool,
    outgoing: Outgoing,
    reconciling: bool,
    /// Branches whose exits finished while a reconcile was building, dropped once it has committed.
    departed: Vec<u64>,
}

impl DynState {
    fn items(&self) -> impl Iterator<Item = &Child> {
        self.branches.iter().flat_map(|branch| &branch.children)
    }
}

enum SlotState {
    Static(Child),
    Dynamic(DynState),
}

/// Shared host state: the container's layout node plus its slots in order. Never borrowed across user code: a fragment reconcile reads its slot, releases the borrow to build items, and commits them in one borrow at the end, so what a build reaches sees the last committed children and a build that panics leaves them standing.
struct HostState {
    node: NodeId,
    slots: Vec<SlotState>,
    version: RwSignal<u64>,
}

fn dyn_slot(st: &HostState, index: usize) -> &DynState {
    match &st.slots[index] {
        SlotState::Dynamic(dyn_state) => dyn_state,
        SlotState::Static(_) => unreachable!("a fragment slot is never static"),
    }
}

fn dyn_slot_mut(st: &mut HostState, index: usize) -> &mut DynState {
    match &mut st.slots[index] {
        SlotState::Dynamic(dyn_state) => dyn_state,
        SlotState::Static(_) => unreachable!("a fragment slot is never static"),
    }
}

fn flatten_nodes(slots: &[SlotState]) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    for slot in slots {
        match slot {
            SlotState::Static(child) => nodes.push(child.node()),
            SlotState::Dynamic(dyn_state) => nodes.extend(dyn_state.items().map(Child::node)),
        }
    }
    nodes
}

fn collect_children(slots: &[SlotState]) -> Vec<Child> {
    let mut out = Vec::new();
    for slot in slots {
        match slot {
            SlotState::Static(child) => out.push(child.clone()),
            SlotState::Dynamic(dyn_state) => out.extend(dyn_state.items().cloned()),
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn reconcile_slot<Item, KeyFn, B, Sync>(
    state: &Rc<RefCell<HostState>>,
    index: usize,
    items: Vec<Item>,
    entering: bool,
    started: RwSignal<u64>,
    keyer: &KeyFn,
    build: &B,
    sync: &Sync,
) where
    KeyFn: Fn(&Item, usize) -> u64,
    B: Fn(Item, u64, bool) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    Sync: Fn(&Item, u64),
{
    let (old_branches, host_is_row, outgoing) = {
        let mut st = state.borrow_mut();
        let dyn_state = dyn_slot_mut(&mut st, index);
        dyn_state.reconciling = true;
        (
            dyn_state.branches.clone(),
            dyn_state.is_row,
            dyn_state.outgoing,
        )
    };
    let building = Building { state, index };
    let old_keys: Vec<u64> = old_branches.iter().map(|branch| branch.key).collect();

    // Indexed by key hash so a persisting key reuses its widgets and nodes.
    let (mut old, strays) = index_by_key(old_keys.iter().copied(), old_branches);
    let mut occurrences = Occurrences::new();

    let mut branches: Vec<Branch> = Vec::with_capacity(items.len());
    // An item build that panics leaves the committed slot as it was, so the pass frees the items it had already built along with what the failed one left.
    let mut pass = BuildPass::start();
    // Turned back only once every item has built, so a pass that fails leaves a leaving branch leaving.
    let mut returning = Vec::new();
    for (idx, item) in items.into_iter().enumerate() {
        let key = occurrences.identify(keyer(&item, idx));
        // Before the reuse decision, so an item keeping its key sees the value it now carries.
        sync(&item, key);
        let branch = match old.remove(&key) {
            Some(existing) => {
                returning.push(existing.departure.clone());
                existing
            }
            None => {
                let opened = RefCell::new(None);
                let children = pass
                    .build_group(|| {
                        let departure = Departure::open(entering);
                        let built = build(item, key, host_is_row)?;
                        departure.hands(built.iter().map(|item| item.layout_node()));
                        *opened.borrow_mut() = Some(departure);
                        Ok(built)
                    })
                    .expect("fragment item build");
                let departure = opened.into_inner().expect("the build opened its departure");
                Branch {
                    key,
                    children,
                    departure,
                }
            }
        };
        branches.push(branch);
    }
    pass.keep();
    for departure in returning {
        departure.come_back();
    }
    if outgoing == Outgoing::PlayingTheirExits
        && keep_departures(&old_keys, &mut old, &mut branches)
    {
        started.update(|n| *n = n.wrapping_add(1));
    }

    let mut st = state.borrow_mut();
    // Captured before writing back, so the gap can be re-applied as a per-item margin without re-borrowing.
    let dyn_state = dyn_slot_mut(&mut st, index);
    dyn_state.branches = branches;
    let (gap, is_row) = (dyn_state.gap, dyn_state.is_row);
    let item_nodes: Vec<NodeId> = dyn_state.items().map(Child::node).collect();
    let departed = std::mem::take(&mut dyn_state.departed);

    // Reorder, insert and drop across the whole host node, then free the nodes of items that went away.
    let nodes = flatten_nodes(&st.slots);
    let node = st.node;
    let version = st.version;
    drop(st);
    drop(building);

    let _ = set_children(node, &nodes);
    // A `for … gap:N` has no box to carry a container gap, so the spacing lives on the items. Re-applied each reconcile, so a reordered item landing first loses its margin and one leaving the front gains it.
    if gap != 0.0 {
        for (i, &item) in item_nodes.iter().enumerate() {
            set_leading_margin(item, is_row, if i == 0 { 0.0 } else { gap });
        }
    }
    for branch in old.into_values().chain(strays) {
        for child in &branch.children {
            dispose_child(child);
        }
    }
    version.update(|v| *v = v.wrapping_add(1));
    if !departed.is_empty() {
        drop_departed(state, index, &departed);
    }
}

/// Marks a slot's reconcile as building until it drops, including by an unwind.
struct Building<'a> {
    state: &'a Rc<RefCell<HostState>>,
    index: usize,
}

impl Drop for Building<'_> {
    fn drop(&mut self) {
        dyn_slot_mut(&mut self.state.borrow_mut(), self.index).reconciling = false;
    }
}

/// Moves each removed branch that has an exit to play out of `old` and back among `branches`, after the branch it followed, so it leaves from the place it held. Answers whether any exit started.
fn keep_departures(
    old_keys: &[u64],
    old: &mut HashMap<u64, Branch>,
    branches: &mut Vec<Branch>,
) -> bool {
    let present: HashSet<u64> = branches.iter().map(|branch| branch.key).collect();
    let mut after: HashMap<Option<u64>, Vec<Branch>> = HashMap::new();
    let mut previous = None;
    let mut started = false;
    for &key in old_keys {
        if present.contains(&key) {
            previous = Some(key);
            continue;
        }
        let Some(branch) = old.get(&key) else {
            continue;
        };
        let already = branch.departure.is_leaving_now();
        if !already && !branch.departure.leave() {
            continue;
        }
        started |= !already;
        let branch = old.remove(&key).expect("the branch was just found");
        after.entry(previous).or_default().push(branch);
    }
    if after.is_empty() {
        return started;
    }
    let placed = std::mem::take(branches);
    branches.extend(after.remove(&None).unwrap_or_default());
    for branch in placed {
        let key = branch.key;
        branches.push(branch);
        branches.extend(after.remove(&Some(key)).unwrap_or_default());
    }
    started
}

/// Disposes the leaving branches among `done` whose exits have finished. Mid-reconcile it only notes them, since that reconcile is about to commit the branches as they were.
fn drop_departed(state: &Rc<RefCell<HostState>>, index: usize, done: &[u64]) {
    let (node, nodes, version, gone) = {
        let mut st = state.borrow_mut();
        let dyn_state = dyn_slot_mut(&mut st, index);
        if dyn_state.reconciling {
            dyn_state.departed.extend_from_slice(done);
            return;
        }
        let (gone, kept): (Vec<Branch>, Vec<Branch>) = std::mem::take(&mut dyn_state.branches)
            .into_iter()
            .partition(|branch| branch.departure.is_leaving_now() && done.contains(&branch.key));
        dyn_state.branches = kept;
        (st.node, flatten_nodes(&st.slots), st.version, gone)
    };
    if gone.is_empty() {
        return;
    }
    let _ = set_children(node, &nodes);
    for child in gone.iter().flat_map(|branch| &branch.children) {
        dispose_child(child);
    }
    version.update(|v| *v = v.wrapping_add(1));
}

/// The dynamic child store a container embeds when it holds at least one reactive fragment. Owns the slots, which the reconcile effects fill; the container delegates render/hit-test to it.
pub(crate) struct DynHost {
    state: Rc<RefCell<HostState>>,
    version: RwSignal<u64>,
}

impl DynHost {
    /// `node` is the already-registered container node; `slots` are its children in order. Fragments reconcile their items straight into `node`.
    pub(crate) fn build(node: NodeId, slots: Vec<ChildSlot>) -> Result<Self, LayoutError> {
        let version = signal(0u64);
        let state = Rc::new(RefCell::new(HostState {
            node,
            slots: Vec::with_capacity(slots.len()),
            version,
        }));

        // Fixed by now, since the node's style was set when it was created, so a gap fragment can capture which margin edge to space its items on once.
        let host_is_row = container_is_row(node);

        // In order, statics as children and dynamics as empty placeholders, so a fragment effect flattens the complete slot structure and sibling order holds.
        let mut specs: Vec<(usize, FragmentSpec)> = Vec::new();
        {
            let mut st = state.borrow_mut();
            for slot in slots {
                let index = st.slots.len();
                match slot {
                    ChildSlot::Static(item) => st.slots.push(SlotState::Static(make_child(item))),
                    ChildSlot::Dynamic(spec) => {
                        st.slots.push(SlotState::Dynamic(DynState {
                            gap: spec.gap,
                            outgoing: spec.outgoing,
                            is_row: host_is_row,
                            ..Default::default()
                        }));
                        specs.push((index, spec));
                    }
                }
            }
        }

        for (index, spec) in specs {
            (spec.install)(state.clone(), index);
        }

        let nodes = flatten_nodes(&state.borrow().slots);
        let _ = set_children(node, &nodes);

        Ok(Self { state, version })
    }

    /// The current children's render boundaries, in the order they are painted, those `raised` names last. Subscribes to reconciles so the container's `view()` re-emits the new/reordered set.
    pub(crate) fn child_boundaries(&self, raised: &[NodeId]) -> Vec<RenderNode> {
        self.version.get();
        let st = self.state.borrow();
        let mut children = Vec::new();
        for slot in &st.slots {
            match slot {
                SlotState::Static(child) => children.push(child),
                SlotState::Dynamic(dyn_state) => children.extend(dyn_state.items()),
            }
        }
        crate::layout_item::paint_order(children, raised)
            .into_iter()
            .map(|c| c.segment.boundary())
            .collect()
    }

    /// Dispatch an event to the current children (cheap `Rc`-clone flatten, so hit-testing sees every live item in order).
    pub(crate) fn dispatch(&self, event: &Event) -> EventResult {
        let mut children = collect_children(&self.state.borrow().slots);
        dispatch_container_event(&mut children, event)
    }
}

#[cfg(test)]
#[path = "child_host.test.rs"]
mod tests;
