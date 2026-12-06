//! Transparent reactive regions inside a container.
//!
//! A container's children are a sequence of [`ChildSlot`]s, each either a fixed widget or a reactive *fragment* — a keyed, reconciling region that has **no box of its own**. A fragment reconciles its items directly into the *host container's* layout node, so the items are real siblings of the static children: they inherit the host's flex direction, gap and alignment, resolved at layout time (like the web's transparent `array.map(...)`, which Taffy can't express via `display:contents`). This is what makes a reactive `for`/`if` flow horizontally inside a `row` without a wrapper imposing a column axis.
//!
//! Reconciliation reuses the host node via [`set_children`] (which replaces all of a node's children in order), re-flattening every slot on each change — so several fragments and static siblings interleave correctly. Compare [`crate::reactive_list::ReactiveList`], which is the boxed, standalone variant.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::Event;
use reactive_core::{ReadSignal, RwSignal, effect, signal};
use ui_tree::{EventResult, RenderNode};

use crate::context::{container_is_row, set_children, set_leading_margin};
use crate::keyed_values::KeyedValues;
use crate::layout_item::{BuildPass, Child, LayoutItem, dispose_child, make_child};
use crate::pointer::dispatch_container_event;
use crate::row_keys::{Occurrences, index_by_key};
use crate::serial::Serial;

fn hash_key<K: Hash>(k: &K) -> u64 {
    let mut h = DefaultHasher::new();
    k.hash(&mut h);
    h.finish()
}

/// One child position in a container: a fixed widget, or a reactive fragment (built lazily once the host node exists). Produced by [`ChildSlot::stat`] / [`fragment`] / [`fragment_keyed`] / [`fragment_positional`].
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
}

/// A keyed reactive region — `for item in $items key <expr>` (identity-stable reconciliation). `gap` is laid out as a main-axis leading margin between consecutive items (see `reconcile_slot`), so the region still flows transparently in the host's direction (horizontal in a `row`) instead of becoming a boxed list; pass `0.0` for none.
pub fn fragment<Item, Key, S, K, B>(source: S, key: K, build: B, gap: f32) -> ChildSlot
where
    Key: Hash + 'static,
    Item: 'static,
    S: Fn() -> Vec<Item> + 'static,
    K: Fn(&Item) -> Key + 'static,
    B: Fn(Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
{
    make_fragment(
        source,
        move |item: &Item, _idx: usize| hash_key(&key(item)),
        move |item, _, _| Ok(vec![build(item)?]),
        |_, _| {},
        gap,
    )
}

/// A keyed reactive region whose builder receives a live handle to its item rather than a copy, as [`ReactiveList::keyed`](crate::reactive_list::ReactiveList::keyed) does for a boxed list: an item that keeps its key keeps its widget and follows what it now carries. `gap` as in [`fragment`].
pub fn fragment_keyed<Item, Key, S, K, B>(source: S, key: K, build: B, gap: f32) -> ChildSlot
where
    Key: Hash + 'static,
    Item: Clone + 'static,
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

/// A keyless reactive region — `for item in $items`. It is a [`fragment_keyed`] whose key is the item's index, so the item at a position keeps its widget and its handle follows whatever now sits there, through an append, a reorder or an edit in place alike. `gap` as in [`fragment`].
pub fn fragment_positional<Item, S, B>(source: S, build: B, gap: f32) -> ChildSlot
where
    Item: Clone + 'static,
    S: Fn() -> Vec<Item> + 'static,
    B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
{
    make_held_fragment(source, |_item: &Item, idx: usize| idx as u64, build, gap)
}

/// A region of a view that builds one branch per item, `if`, `match` or `for` alike, each branch's children spliced into the host as siblings of its own children, so they take its direction and gap as the same children written in place would. A branch holding a region of its own is laid out inside one box in the host's direction, since a region can only reconcile into a host's node.
pub fn fragment_branches<Item, Key, S, K, B>(source: S, key: K, build: B, gap: f32) -> ChildSlot
where
    Key: Hash + 'static,
    Item: 'static,
    S: Fn() -> Vec<Item> + 'static,
    K: Fn(&Item) -> Key + 'static,
    B: Fn(Item) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
{
    make_fragment(
        source,
        move |item: &Item, _idx: usize| hash_key(&key(item)),
        move |item, _, host_is_row| siblings(build(item)?, host_is_row),
        |_, _| {},
        gap,
    )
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
    Item: Clone + 'static,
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
    )
}

fn make_fragment<Item, S, B, KeyFn, Sync>(
    source: S,
    keyer: KeyFn,
    build: B,
    sync: Sync,
    gap: f32,
) -> ChildSlot
where
    Item: 'static,
    S: Fn() -> Vec<Item> + 'static,
    B: Fn(Item, u64, bool) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + 'static,
    KeyFn: Fn(&Item, usize) -> u64 + 'static,
    Sync: Fn(&Item, u64) + 'static,
{
    let install = Box::new(move |state: Rc<RefCell<HostState>>, index: usize| {
        let serial = Serial::new();
        effect(move || {
            let items = source();
            serial.run(items, |items| {
                reconcile_slot(&state, index, items, &keyer, &build, &sync)
            });
        });
    });
    ChildSlot::Dynamic(FragmentSpec { install, gap })
}

/// The reconciled items of one dynamic slot, plus their key hashes (mirrors `ReactiveList`'s `ListState`). `gap` (px) is spaced between consecutive items as a main-axis leading margin — `left` when `is_row`, else `top`; both are captured once from the host when the slot is built (`0.0` gap = no margin work).
#[derive(Default)]
struct DynState {
    items: Vec<Child>,
    /// How many of `items` each key built, in order: a branch is a group of siblings.
    spans: Vec<usize>,
    keys: Vec<u64>,
    gap: f32,
    is_row: bool,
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

fn flatten_nodes(slots: &[SlotState]) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    for slot in slots {
        match slot {
            SlotState::Static(child) => nodes.push(child.node()),
            SlotState::Dynamic(dyn_state) => nodes.extend(dyn_state.items.iter().map(Child::node)),
        }
    }
    nodes
}

fn collect_children(slots: &[SlotState]) -> Vec<Child> {
    let mut out = Vec::new();
    for slot in slots {
        match slot {
            SlotState::Static(child) => out.push(child.clone()),
            SlotState::Dynamic(dyn_state) => out.extend(dyn_state.items.iter().cloned()),
        }
    }
    out
}

fn reconcile_slot<Item, KeyFn, B, Sync>(
    state: &Rc<RefCell<HostState>>,
    index: usize,
    items: Vec<Item>,
    keyer: &KeyFn,
    build: &B,
    sync: &Sync,
) where
    KeyFn: Fn(&Item, usize) -> u64,
    B: Fn(Item, u64, bool) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    Sync: Fn(&Item, u64),
{
    let (old_items, old_keys, old_spans, host_is_row) = match &state.borrow().slots[index] {
        SlotState::Dynamic(dyn_state) => (
            dyn_state.items.clone(),
            dyn_state.keys.clone(),
            dyn_state.spans.clone(),
            dyn_state.is_row,
        ),
        SlotState::Static(_) => unreachable!("a fragment slot is never static"),
    };
    let mut old_items = old_items.into_iter();
    let old_groups: Vec<Vec<Child>> = old_spans
        .iter()
        .map(|&span| old_items.by_ref().take(span).collect())
        .collect();

    // Indexed by key hash so a persisting key reuses its widgets and nodes.
    let (mut old, strays) = index_by_key(old_keys, old_groups);
    let mut occurrences = Occurrences::new();

    let mut new_items: Vec<Child> = Vec::with_capacity(items.len());
    let mut keys: Vec<u64> = Vec::with_capacity(items.len());
    let mut spans: Vec<usize> = Vec::with_capacity(items.len());
    // An item build that panics leaves the committed slot as it was, so the pass frees the items it had already built along with what the failed one left.
    let mut pass = BuildPass::start();
    for (idx, item) in items.into_iter().enumerate() {
        let k = occurrences.identify(keyer(&item, idx));
        // Before the reuse decision, so an item keeping its key sees the value it now carries.
        sync(&item, k);
        let group = match old.remove(&k) {
            Some(existing) => existing,
            None => pass
                .build_group(|| build(item, k, host_is_row))
                .expect("fragment item build"),
        };
        spans.push(group.len());
        new_items.extend(group);
        keys.push(k);
    }
    pass.keep();

    let mut st = state.borrow_mut();
    // Captured before writing back, so the gap can be re-applied as a per-item margin without re-borrowing.
    let (gap, is_row, item_nodes) = if let SlotState::Dynamic(dyn_state) = &mut st.slots[index] {
        let item_nodes: Vec<NodeId> = new_items.iter().map(Child::node).collect();
        dyn_state.items = new_items;
        dyn_state.keys = keys;
        dyn_state.spans = spans;
        (dyn_state.gap, dyn_state.is_row, item_nodes)
    } else {
        (0.0, false, Vec::new())
    };

    // Reorder, insert and drop across the whole host node, then free the nodes of items that went away.
    let nodes = flatten_nodes(&st.slots);
    let node = st.node;
    let version = st.version;
    drop(st);

    let _ = set_children(node, &nodes);
    // A `for … gap:N` has no box to carry a container gap, so the spacing lives on the items. Re-applied each reconcile, so a reordered item landing first loses its margin and one leaving the front gains it.
    if gap != 0.0 {
        for (i, &item) in item_nodes.iter().enumerate() {
            set_leading_margin(item, is_row, if i == 0 { 0.0 } else { gap });
        }
    }
    for child in old.into_values().chain(strays).flatten() {
        dispose_child(&child);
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

    /// The current children's render boundaries, in order. Subscribes to reconciles so the container's `view()` re-emits the new/reordered set.
    pub(crate) fn child_boundaries(&self) -> Vec<RenderNode> {
        self.version.get();
        let st = self.state.borrow();
        let mut children = Vec::new();
        for slot in &st.slots {
            match slot {
                SlotState::Static(child) => children.push(child),
                SlotState::Dynamic(dyn_state) => children.extend(dyn_state.items.iter()),
            }
        }
        crate::layout_item::paint_order(children)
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
