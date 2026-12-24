//! [`ReactiveList`]: children reconciled from a signal by key, reusing the widgets whose keys persist.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use motion_core::Curve;
use platform_core::Event;
use reactive_core::{ReadSignal, RwSignal, effect, signal};
use ui_tree::{Component, EventResult, RenderNode};

use crate::context::{layout_signal, new_container, set_children};
use crate::keyed_values::{KeyedValues, RowItem};
use crate::layout_item::{BuildPass, Child, LayoutItem, TrackedChildren, dispose_child};
use crate::pointer::dispatch_container_event;
use crate::presence::{Departure, watch_exits};
use crate::row_keys::{Occurrences, index_by_key};
use crate::serial::Serial;

/// A key erased to a `u64` so the list state stays non-generic. A collision would reuse the wrong item's node, but a 64-bit hash makes that astronomically unlikely for the small, distinct keys a list uses.
fn hash_key<K: Hash>(k: &K) -> u64 {
    let mut h = DefaultHasher::new();
    k.hash(&mut h);
    h.finish()
}

/// Shared reconciliation state, never borrowed across user code: a reconcile releases it to build rows and commits the new ones in one borrow at the end, so a build that panics leaves the last committed list standing.
struct ListState {
    node: NodeId,
    children: TrackedChildren,
    keys: Vec<u64>,
    /// Bumped when a row starts leaving, so the exit watcher subscribes to its progress.
    started: RwSignal<u64>,
    /// The curve rows slide under when the layout moves them, once the list animates its layout.
    layout: Option<Curve>,
    reconciling: bool,
    /// Rows whose exits finished while a reconcile was building, dropped once it has committed.
    departed: Vec<u64>,
}

/// A reactive list: `for item in $items key id` (or, keyless, `for item in $items`) in `.rsx`. Re-runs its source reactively and reconciles the item widgets — a row whose key persists keeps its node and widget, new keys are built, gone ones are disposed, and the layout children are reordered — instead of rebuilding the whole block on every change. [`new`](Self::new) and [`with_style`](Self::with_style) key each row on its item and hand the builder an owned copy; [`keyed`](Self::keyed) and [`positional`](Self::positional) hand it a live handle on the item, keyed on an identity or on the row's index.
pub struct ReactiveList {
    node: NodeId,
    rect: ReadSignal<Rect>,
    state: Rc<RefCell<ListState>>,
    // Bumped on every reconcile, so `view()` re-emits the new child group.
    version: RwSignal<u64>,
}

impl ReactiveList {
    /// Runs the reconciled items along the horizontal axis instead of stacking them.
    ///
    /// Every constructor builds a column, because a list's own node exists before it is attached and cannot ask a parent it does not have yet. A `for` written inside a `row` reconciles into that row as a transparent fragment and never reaches here; one that *cannot* — inside a reactive `if`, say, which owns a node of its own — is boxed, and this is how it learns which way its items run.
    pub fn as_row(self) -> Self {
        crate::context::set_container_row(self.node);
        self
    }

    /// Slides rows to wherever the layout moves them, under `curve`, instead of letting them jump; a row leaving through an exit its boxes play also gives up its space as that exit starts, so the list closes over the exit's duration rather than jumping once it ends.
    pub fn animate_layout(self, curve: impl Into<Curve>) -> Self {
        let curve = curve.into();
        let mut st = self.state.borrow_mut();
        st.layout = Some(curve);
        for child in &mut st.children {
            child.animate_layout(curve);
        }
        drop(st);
        self
    }

    /// `source` reads the reactive item collection; `key` extracts a stable identity per item; `build` constructs one widget per item, creating its nodes against the live (thread-local) layout tree from inside the reconcile effect.
    pub fn new<Item, Key, S, K, B>(
        source: S,
        key: K,
        build: B,
        gap: f32,
    ) -> Result<Self, LayoutError>
    where
        Key: Hash + 'static,
        Item: 'static,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::build(
            LayoutStyle::new().flex_column().gap(gap),
            source,
            build,
            move |item: &Item, _idx: usize| hash_key(&key(item)),
        )
    }

    /// Keyed like [`new`](Self::new)/`with_gap`, but the caller supplies the container's [`LayoutStyle`] — flex direction, gap, alignment. Use it for a horizontal reactive row (e.g. a bar's workspace chips), which the column-oriented constructors can't express.
    pub fn with_style<Item, Key, S, K, B>(
        container_style: LayoutStyle,
        source: S,
        key: K,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: Hash + 'static,
        Item: 'static,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::build(
            container_style,
            source,
            build,
            move |item: &Item, _idx: usize| hash_key(&key(item)),
        )
    }

    /// Keyed like [`with_style`](Self::with_style), for rows that stand in for one another rather than come and go: a row the source stops returning is taken out at once, without playing its exit, while a row built after the list first was still plays its entrance. For a region that shows one form of a thing at a time, where the form going is replaced by the one coming. What a row builds still plays its exit as whatever holds the list takes the list out.
    pub fn swapping<Item, Key, S, K, B>(
        container_style: LayoutStyle,
        source: S,
        key: K,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: Hash + 'static,
        Item: 'static,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::build_with_sync(
            container_style,
            source,
            move |item, _| build(item),
            move |item: &Item, _idx: usize| hash_key(&key(item)),
            |_, _| {},
            Churn {
                arrived: |_: &Item| true,
                removed: |_| false,
            },
        )
    }

    /// A keyed list whose builder receives a **live handle** to its item rather than a copy of it.
    ///
    /// The difference decides what a row is allowed to be. With an owned snapshot, a key that persists reuses the widget and the new value is discarded — so a row that must follow its data has to be keyed on that data, which rebuilds it and throws away whatever local state it held: a caret, a drag in progress, a scroll position. Keying on identity and reading the value through a handle separates the two questions — the key decides whether this is still the same row, the handle carries what that row now says. A row is woken only when its item differs from the one it held, so an edit to one item runs what that row reads and nothing of the others.
    ///
    /// Use [`Self::new`] where a row genuinely *is* its value, which most lists are, and this where a row outlives its contents.
    pub fn keyed<Item, Key, S, K, B>(source: S, key: K, build: B) -> Result<Self, LayoutError>
    where
        Key: Hash + 'static,
        Item: RowItem,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::build_held(
            LayoutStyle::new().flex_column(),
            source,
            move |item: &Item, _idx: usize| hash_key(&key(item)),
            build,
        )
    }

    /// A keyless reactive list: `for item in $items` with no `key` clause. It is a [`keyed`](Self::keyed) list whose key is the row's index, so the row at a position stays and its handle follows whatever item now sits there: an append or truncate reuses every surviving row, and a reorder or an edit in place reaches each row through its handle.
    pub fn positional<Item, S, B>(source: S, build: B, gap: f32) -> Result<Self, LayoutError>
    where
        Item: RowItem,
        S: Fn() -> Vec<Item> + 'static,
        B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::build_held(
            LayoutStyle::new().flex_column().gap(gap),
            source,
            |_item: &Item, idx: usize| idx as u64,
            build,
        )
    }

    fn build_held<Item, S, KeyFn, B>(
        container_style: LayoutStyle,
        source: S,
        keyer: KeyFn,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Item: RowItem,
        S: Fn() -> Vec<Item> + 'static,
        KeyFn: Fn(&Item, usize) -> u64 + 'static,
        B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        // Held outside `ListState` so that stays non-generic.
        let values = KeyedValues::new();
        let held = values.clone();
        Self::build_with_sync(
            container_style,
            source,
            move |item: Item, k: u64| build(held.hold(item, k)),
            keyer,
            move |item: &Item, k: u64| values.sync(item, k),
            every_row(),
        )
    }

    fn build<Item, S, B, KeyFn>(
        container_style: LayoutStyle,
        source: S,
        build: B,
        keyer: KeyFn,
    ) -> Result<Self, LayoutError>
    where
        Item: 'static,
        S: Fn() -> Vec<Item> + 'static,
        B: Fn(Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        KeyFn: Fn(&Item, usize) -> u64 + 'static,
    {
        Self::build_with_sync(
            container_style,
            source,
            move |item, _| build(item),
            keyer,
            |_, _| {},
            every_row(),
        )
    }

    /// The list every constructor builds, its rows playing their entrances and exits as `churn` tells.
    pub(crate) fn build_with_sync<Item, S, B, KeyFn, Sync, Arrived, Removed>(
        container_style: LayoutStyle,
        source: S,
        build: B,
        keyer: KeyFn,
        sync: Sync,
        churn: Churn<Arrived, Removed>,
    ) -> Result<Self, LayoutError>
    where
        Item: 'static,
        S: Fn() -> Vec<Item> + 'static,
        B: Fn(Item, u64) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        KeyFn: Fn(&Item, usize) -> u64 + 'static,
        Sync: Fn(&Item, u64) + 'static,
        Arrived: Fn(&Item) -> bool + 'static,
        Removed: Fn(u64) -> bool + 'static,
    {
        let node = new_container(container_style, &[])?;
        let rect = layout_signal(node).expect("list container is registered");
        let state = Rc::new(RefCell::new(ListState {
            node,
            children: Vec::new(),
            keys: Vec::new(),
            started: signal(0u64),
            layout: None,
            reconciling: false,
            departed: Vec::new(),
        }));
        let version = signal(0u64);
        watch_departures(&state, version);

        let eff_state = Rc::clone(&state);
        let eff_version = version;
        let serial = Serial::new();
        let initial = Cell::new(true);
        effect(move || {
            let items = source();
            let entering = !initial.replace(false);
            serial.run(items, |items| {
                reconcile(
                    &eff_state,
                    items,
                    entering,
                    Rows {
                        keyer: &keyer,
                        build: &build,
                        sync: &sync,
                        churn: &churn,
                    },
                )
            });
            eff_version.update(|v| *v = v.wrapping_add(1));
        });

        Ok(Self {
            node,
            rect,
            state,
            version,
        })
    }
}

/// Disposes each removed row once every exit its boxes play has finished.
fn watch_departures(state: &Rc<RefCell<ListState>>, version: RwSignal<u64>) {
    let watched = Rc::clone(state);
    let removed = Rc::clone(state);
    let started = state.borrow().started;
    watch_exits(
        move || {
            started.get();
            let st = watched.borrow();
            st.keys
                .iter()
                .zip(&st.children)
                .filter_map(|(k, child)| {
                    child
                        .departure()
                        .filter(|departure| departure.is_leaving_now())
                        .map(|departure| (*k, departure.clone()))
                })
                .collect()
        },
        move |done| {
            if drop_departed(&removed, &done) {
                version.update(|v| *v = v.wrapping_add(1));
            }
        },
    );
}

/// Which of the rows a list builds or stops building came into the list or were taken out of it, and so play their entrances and exits, rather than only coming into or leaving what the list builds now, which happens at once.
pub(crate) struct Churn<Arrived, Removed> {
    /// Whether the item of a row about to be built is new to the list.
    pub(crate) arrived: Arrived,
    /// Whether the row held under a key the source stopped returning was taken out of the list.
    pub(crate) removed: Removed,
}

/// The churn of a list that builds all its items: every row built after the list first was arrives, and every row left out was taken out.
fn every_row<Item>() -> Churn<impl Fn(&Item) -> bool, impl Fn(u64) -> bool> {
    Churn {
        arrived: |_: &Item| true,
        removed: |_| true,
    }
}

/// What a list makes its rows with.
struct Rows<'a, KeyFn, B, Sync, Arrived, Removed> {
    keyer: &'a KeyFn,
    build: &'a B,
    sync: &'a Sync,
    churn: &'a Churn<Arrived, Removed>,
}

fn reconcile<Item, KeyFn, B, Sync, Arrived, Removed>(
    state: &Rc<RefCell<ListState>>,
    items: Vec<Item>,
    entering: bool,
    rows: Rows<'_, KeyFn, B, Sync, Arrived, Removed>,
) where
    KeyFn: Fn(&Item, usize) -> u64,
    B: Fn(Item, u64) -> Result<Box<dyn LayoutItem>, LayoutError>,
    Sync: Fn(&Item, u64),
    Arrived: Fn(&Item) -> bool,
    Removed: Fn(u64) -> bool,
{
    let Rows {
        keyer,
        build,
        sync,
        churn,
    } = rows;
    let (container, started, layout, old_keys, old_children) = {
        let mut st = state.borrow_mut();
        st.reconciling = true;
        (
            st.node,
            st.started,
            st.layout,
            st.keys.clone(),
            st.children.clone(),
        )
    };
    let building = Building(state);

    // Indexed by key hash so a persisting key reuses its widget and node.
    let (mut old, strays) = index_by_key(old_keys.iter().copied(), old_children);
    let mut occurrences = Occurrences::new();

    let mut children: TrackedChildren = Vec::with_capacity(items.len());
    let mut keys: Vec<u64> = Vec::with_capacity(items.len());

    // A row build that panics leaves the committed list as it was, so the pass frees the rows it had already built along with what the failed row left.
    let mut pass = BuildPass::start();
    // Turned back only once every row has built, so a pass that fails leaves a leaving row leaving.
    let mut returning = Vec::new();
    for (idx, item) in items.into_iter().enumerate() {
        let k = occurrences.identify(keyer(&item, idx));
        // Before the reuse decision, so a row keeping its key sees the value it now carries.
        sync(&item, k);
        let child = match old.remove(&k) {
            Some(existing) => {
                returning.extend(existing.departure().cloned());
                existing
            }
            None => {
                let entering = entering && (churn.arrived)(&item);
                let opened = RefCell::new(None);
                let mut built = pass
                    .build_child(|| {
                        let departure = Departure::open(entering);
                        let built = build(item, k)?;
                        departure.hands([built.layout_node()]);
                        *opened.borrow_mut() = Some(departure);
                        Ok(built)
                    })
                    .expect("reactive list item build");
                if let Some(departure) = opened.into_inner() {
                    built.leaves_through(departure);
                }
                if let Some(curve) = layout {
                    built.animate_layout(curve);
                }
                built
            }
        };
        children.push(child);
        keys.push(k);
    }
    pass.keep();
    for departure in returning {
        departure.come_back();
    }

    if keep_departures(
        &old_keys,
        &mut old,
        &mut children,
        &mut keys,
        &churn.removed,
    ) {
        started.update(|n| *n = n.wrapping_add(1));
    }

    let nodes = flow(&children, layout.is_some());
    let departed = {
        let mut st = state.borrow_mut();
        st.children = children;
        st.keys = keys;
        std::mem::take(&mut st.departed)
    };
    drop(building);

    // `set_children` first, so disposed nodes are detached before their owners withdraw and the ids are freed.
    let _ = set_children(container, &nodes);
    for child in old.into_values().chain(strays) {
        dispose_child(&child);
    }
    if !departed.is_empty() {
        drop_departed(state, &departed);
    }
}

/// The nodes that take part in the list's layout. A list that animates its layout leaves a leaving row out, so the rows after it close the gap while it plays its exit where it was.
fn flow(children: &[Child], closes_gaps: bool) -> Vec<NodeId> {
    children
        .iter()
        .filter(|child| {
            let out = closes_gaps && child.is_leaving();
            child.set_out_of_flow(out);
            !out
        })
        .map(Child::node)
        .collect()
}

/// Marks a reconcile as building rows until it drops, including by an unwind.
struct Building<'a>(&'a Rc<RefCell<ListState>>);

impl Drop for Building<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().reconciling = false;
    }
}

/// Moves each row taken out of the list, as `removed` tells it, that has an exit to play out of `old` and back into the list, next to the row it followed, so it leaves from the place it held. Answers whether any exit started.
fn keep_departures(
    old_keys: &[u64],
    old: &mut HashMap<u64, Child>,
    children: &mut TrackedChildren,
    keys: &mut Vec<u64>,
    removed: impl Fn(u64) -> bool,
) -> bool {
    let present: HashSet<u64> = keys.iter().copied().collect();
    let mut after: HashMap<Option<u64>, Vec<(u64, Child)>> = HashMap::new();
    let mut previous = None;
    let mut started = false;
    for &k in old_keys {
        if present.contains(&k) {
            previous = Some(k);
            continue;
        }
        let Some(child) = old.get_mut(&k) else {
            continue;
        };
        if !removed(k) {
            continue;
        }
        let already = child.is_leaving();
        if !already && !child.departure().is_some_and(Departure::leave) {
            continue;
        }
        started |= !already;
        let child = old.remove(&k).expect("the row was just found");
        after.entry(previous).or_default().push((k, child));
    }
    if after.is_empty() {
        return started;
    }
    let placed: Vec<(u64, Child)> = keys.drain(..).zip(children.drain(..)).collect();
    let mut place = |slot: Option<u64>, keys: &mut Vec<u64>, children: &mut TrackedChildren| {
        for (k, child) in after.remove(&slot).unwrap_or_default() {
            keys.push(k);
            children.push(child);
        }
    };
    place(None, keys, children);
    for (k, child) in placed {
        keys.push(k);
        children.push(child);
        place(Some(k), keys, children);
    }
    started
}

/// Disposes the leaving rows among `done` whose exits have finished, answering whether any went. Mid-reconcile it only notes them, since that reconcile is about to commit a list built from the rows as they were.
fn drop_departed(state: &Rc<RefCell<ListState>>, done: &[u64]) -> bool {
    let (container, nodes, gone) = {
        let mut st = state.borrow_mut();
        if st.reconciling {
            st.departed.extend_from_slice(done);
            return false;
        }
        let keys = std::mem::take(&mut st.keys);
        let children = std::mem::take(&mut st.children);
        let mut gone = Vec::new();
        for (k, child) in keys.into_iter().zip(children) {
            if child.is_leaving() && done.contains(&k) {
                gone.push(child);
            } else {
                st.keys.push(k);
                st.children.push(child);
            }
        }
        let nodes = flow(&st.children, st.layout.is_some());
        (st.node, nodes, gone)
    };
    if gone.is_empty() {
        return false;
    }
    let _ = set_children(container, &nodes);
    for child in &gone {
        dispose_child(child);
    }
    true
}

impl LayoutItem for ReactiveList {
    fn layout_node(&self) -> NodeId {
        self.node
    }
}

impl Component for ReactiveList {
    fn view(&self) -> RenderNode {
        // Subscribes to reconciles, so the child group re-emits on add, remove or reorder.
        self.version.get();
        let _ = self.rect.get();
        let st = self.state.borrow();
        let content = RenderNode::group(
            crate::layout_item::paint_order(st.children.iter().collect(), &[])
                .into_iter()
                .map(Child::boundary),
        );
        crate::element::wrap(self.node, content)
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // Snapshotted and the borrow released before dispatch, because a handler may change the list: a row that deletes itself writes a signal this list's source reads, and the write flushes the reconcile effect synchronously through this same `RefCell`. The clone is a handful of `Rc` bumps, and it lets a child removed by the reconcile finish the event it is in the middle of.
        let mut children = self.state.borrow().children.clone();
        dispatch_container_event(&mut children, event)
    }

    fn debug_name(&self) -> &'static str {
        "ReactiveList"
    }
}

#[cfg(test)]
#[path = "reactive_list.test.rs"]
mod tests;
