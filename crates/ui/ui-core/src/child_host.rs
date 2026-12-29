//! Transparent reactive regions inside a container.
//!
//! A container's children are a sequence of [`ChildSlot`]s, each either a fixed widget or a reactive *region*, which holds the branches that stand there now and has **no box of its own**. A branch is a sequence of slots again, so a region stands in a branch of another as it does in a container, at any depth. Whatever the nesting, the container lays out one flat run of boxes: the fixed widgets and what every region holds, in the order they are written, all of them real siblings that take the container's direction, gap and alignment as they are laid out (like the web's transparent `array.map(...)`). This is what lets a reactive `for` flow side by side inside a `row`, and what an `if` inside an `if` shows grow against the container the view wrote.
//!
//! A region reconciles its own branches and nothing else, and tells the container that what it lays out changed. Once every region that followed the same change has reconciled, the container takes the whole run again through [`set_children`], which touches only the boxes that changed, so a change every row of a long list follows costs one pass over the list. A holder that takes items rather than slots cannot take a region in that run: see [`slots_as_items`]. Compare [`crate::reactive_list::ReactiveList`], which is the boxed, standalone variant.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::Event;
use reactive_core::{
    OwnerId, ReadSignal, RowSource, RwSignal, effect, on_cleanup, signal, untrack, without_state,
};
use ui_tree::{EventResult, RenderNode};

use crate::context::{set_children, set_leading_margin};
use crate::disposal::retire;
use crate::keyed_values::{KeyedValues, RowItem};
use crate::layout_item::{BuildPass, Child, LayoutItem, box_item, make_child};
use crate::pointer::dispatch_container_event;
use crate::presence::{Departure, watch_exits};
use crate::row_keys::{Occurrences, hash_key, index_by_key};
use crate::serial::Serial;

/// One child position in a container, or in a branch of a region: a fixed widget, or a reactive region (built once what holds it is). Produced by [`ChildSlot::stat`] / [`fragment`] / [`fragment_positional`] / [`branches`].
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

/// `slots` as the widgets they are where none of them is a region, so what holds them has nothing to follow, else handed back as they came.
pub(crate) fn fixed(slots: Vec<ChildSlot>) -> Result<Vec<Box<dyn LayoutItem>>, Vec<ChildSlot>> {
    if slots
        .iter()
        .any(|slot| matches!(slot, ChildSlot::Dynamic(_)))
    {
        return Err(slots);
    }
    Ok(slots
        .into_iter()
        .filter_map(|slot| match slot {
            ChildSlot::Static(item) => Some(item),
            ChildSlot::Dynamic(_) => None,
        })
        .collect())
}

/// What a component whose root is an `if` builds of the branch taken, as the one item a component is: the widget itself when the branch built one, so its parent lays it out as it would have laid out the widget; otherwise a box laid out by `style` holding them all.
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
    Ok(box_item(crate::Container::from_slots(style, slots)?))
}

/// `slots` for a holder that takes items rather than slots, as a `lazy` or an `overlay` does: each widget as it is, and each region in a box of its own taken out of layout, as [`contents`](LayoutStyle::contents) takes one, so what the region holds is still laid out by the box holding those items.
pub fn slots_as_items(slots: Vec<ChildSlot>) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    slots
        .into_iter()
        .map(|slot| match slot {
            ChildSlot::Static(item) => Ok(item),
            region => Ok(box_item(crate::Container::from_slots(
                LayoutStyle::new().contents(),
                vec![region],
            )?)),
        })
        .collect()
}

/// A generic-erased reactive region. Captures `source`/`key`/`build` behind one closure that, given the container the region stands in, however deep, makes the region with its first branches built and wires what reconciles it. Erasing here keeps [`Region`] non-generic (a container can hold regions over different item types).
pub struct FragmentSpec {
    install: Box<dyn FnOnce(&Rc<Host>) -> Rc<Region>>,
}

/// A keyed reactive region, `for item in $items key <expr>`: `build` is handed a signal of its item, so an item that keeps its key keeps its widgets and follows what it now carries, as a row of a [`ReactiveList`](crate::reactive_list::ReactiveList) does. What one item builds, one widget or several, or regions of its own, stands in the container itself. `gap` is laid out as a main-axis leading margin on the first box of each item but the first, so the region still flows transparently in the container's direction instead of becoming a boxed list; pass `0.0` for none.
pub fn fragment<Item, Key, Built, S, K, B>(source: S, key: K, build: B, gap: f32) -> ChildSlot
where
    Key: Hash + 'static,
    Item: RowItem,
    Built: Into<ChildSlot>,
    S: RowSource<Item>,
    K: Fn(&Item) -> Key + 'static,
    B: Fn(ReadSignal<Item>) -> Result<Vec<Built>, LayoutError> + 'static,
{
    make_held_fragment(
        source,
        move |item: &Item, _idx: usize| hash_key(&key(item)),
        build,
        gap,
    )
}

/// A keyless reactive region, `for item in $items`: a [`fragment`] whose key is the item's index, so the item at a position keeps its widgets and its signal follows whatever now sits there, through an append, a reorder or an edit in place alike. `gap` as in [`fragment`].
pub fn fragment_positional<Item, Built, S, B>(source: S, build: B, gap: f32) -> ChildSlot
where
    Item: RowItem,
    Built: Into<ChildSlot>,
    S: RowSource<Item>,
    B: Fn(ReadSignal<Item>) -> Result<Vec<Built>, LayoutError> + 'static,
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
/// Its children are spliced into the container as siblings of its own children, so they take its direction and gap as the same children written in place would, and so are those of a region the branch holds.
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
        move || Rc::new(vec![source()]),
        |(which, _): &(Which, Held), _| hash_key(which),
        move |(_, value), key| build(held.hold(value.clone(), key)),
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
    match without_state(&source) {
        None => Ok(vec![fragment_branches(outgoing, source, build)]),
        Some((_, held)) => build(signal(held).read_only()),
    }
}

fn make_held_fragment<Item, Built, S, KeyFn, B>(
    source: S,
    keyer: KeyFn,
    build: B,
    gap: f32,
) -> ChildSlot
where
    Item: RowItem,
    Built: Into<ChildSlot>,
    S: RowSource<Item>,
    KeyFn: Fn(&Item, usize) -> u64 + 'static,
    B: Fn(ReadSignal<Item>) -> Result<Vec<Built>, LayoutError> + 'static,
{
    let values = KeyedValues::new();
    let held = values.clone();
    make_fragment(
        move || source.lend(|rows| rows.kept()),
        keyer,
        move |item, key| {
            let built = build(held.hold(item.clone(), key))?;
            Ok(built.into_iter().map(Into::into).collect())
        },
        move |item, key| values.sync(item, key),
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
    S: Fn() -> Rc<Vec<Item>> + 'static,
    B: Fn(&Item, u64) -> Result<Vec<ChildSlot>, LayoutError> + 'static,
    KeyFn: Fn(&Item, usize) -> u64 + 'static,
    Sync: Fn(&Item, u64) + 'static,
{
    let install = Box::new(move |host: &Rc<Host>| {
        let region = Rc::new(Region {
            gap,
            outgoing,
            branches: RefCell::default(),
            stands: Cell::new(true),
            reconciling: Cell::new(false),
            departed: RefCell::default(),
            started: signal(0),
        });
        watch_exits(
            {
                let region = Rc::clone(&region);
                move || region.leaving()
            },
            {
                let (host, region) = (Rc::clone(host), Rc::clone(&region));
                move |done| region.drop_departed(&host, &done)
            },
        );
        let serial = Serial::new();
        let first = Cell::new(true);
        effect({
            let (host, region) = (Rc::clone(host), Rc::clone(&region));
            move || {
                let items = source();
                let first = first.replace(false);
                serial.run(items, |items| {
                    region.reconcile(&host, &items, first, &keyer, &build, &sync)
                });
            }
        });
        region
    });
    ChildSlot::Dynamic(FragmentSpec { install })
}

/// One position of a container, or of a branch, once built.
enum Slot {
    Item {
        child: Rc<Child>,
        /// The leading margin last given to its box for the `gap` of the regions it stands in.
        lead: Cell<f32>,
    },
    Region(Rc<Region>),
}

/// Builds what `slots` hold into the positions of `host`, each region with its first branches.
fn stand(host: &Rc<Host>, slots: Vec<ChildSlot>) -> Vec<Slot> {
    slots
        .into_iter()
        .map(|slot| match slot {
            ChildSlot::Static(item) => Slot::Item {
                child: Rc::new(make_child(item)),
                lead: Cell::new(0.0),
            },
            ChildSlot::Dynamic(spec) => Slot::Region((spec.install)(host)),
        })
        .collect()
}

/// Hands `each` every widget of `slots` in order, those of the regions among them included, with the leading margin its box takes: `lead` for the first, and for the first widget of every branch after the first in a region, that region's gap. Answers whether there was any.
fn walk(slots: &[Slot], lead: f32, each: &mut impl FnMut(&Rc<Child>, &Cell<f32>, f32)) -> bool {
    let mut any = false;
    for slot in slots {
        let lead = if any { 0.0 } else { lead };
        any |= match slot {
            Slot::Item { child, lead: given } => {
                each(child, given, lead);
                true
            }
            Slot::Region(region) => {
                let mut any = false;
                for branch in region.branches.borrow().iter() {
                    any |= walk(&branch.slots, if any { region.gap } else { lead }, each);
                }
                any
            }
        };
    }
    any
}

/// What one key built: a run of slots, kept and let go together, and the exits it waits on as it goes.
struct Branch {
    key: u64,
    slots: Vec<Slot>,
    /// What the build made belongs to it. `None` for one that built nothing, which keeps nothing alive.
    owner: Option<OwnerId>,
    departure: Departure,
}

impl Branch {
    fn build(
        pass: &mut BuildPass,
        host: &Rc<Host>,
        key: u64,
        entering: bool,
        build: impl FnOnce() -> Result<Vec<ChildSlot>, LayoutError>,
    ) -> Result<Rc<Self>, LayoutError> {
        let ((slots, departure), owner) = pass.build_owned(|| {
            let departure = Departure::open(entering);
            let slots = stand(host, build()?);
            departure.hands(slots.iter().filter_map(|slot| match slot {
                Slot::Item { child, .. } => Some(child.node()),
                Slot::Region(_) => None,
            }));
            Ok((slots, departure))
        })?;
        let owner = match slots.is_empty() {
            true => {
                pass.dispose_owned(owner);
                None
            }
            false => Some(owner),
        };
        let branch = Self {
            key,
            slots,
            owner,
            departure,
        };
        if branch.departure.is_withdrawn_now() {
            branch.withdraw();
        }
        Ok(Rc::new(branch))
    }

    fn regions(&self) -> impl Iterator<Item = &Region> {
        self.slots.iter().filter_map(|slot| match slot {
            Slot::Item { .. } => None,
            Slot::Region(region) => Some(&**region),
        })
    }

    /// Shuts every box of the branch, those of the regions in it included, to input and to readers while it is on its way out.
    fn withdraw(&self) {
        self.departure.withdraw();
        for region in self.regions() {
            let branches = region.branches.borrow().clone();
            for branch in branches {
                branch.withdraw();
            }
        }
    }

    /// Starts the exits of the branch, answering whether there is one to wait for.
    fn leave(&self) -> bool {
        let plays = self.departure.leave();
        if plays {
            self.withdraw();
        }
        plays
    }

    /// Frees what `gone` built once nothing is executing inside them, before what else followed the change that took them out can run in them.
    fn dispose(gone: impl IntoIterator<Item = Rc<Self>>) {
        let (mut owners, mut nodes) = (Vec::new(), Vec::new());
        for branch in gone {
            branch.fall();
            walk(&branch.slots, 0.0, &mut |child, _, _| {
                nodes.push(child.node())
            });
            owners.extend(branch.owner);
        }
        if !owners.is_empty() {
            retire(owners, nodes);
        }
    }

    /// Says to every region of the branch that it stands nowhere any more, since its effects may still run until the branch is freed.
    fn fall(&self) {
        for region in self.regions() {
            region.stands.set(false);
            for branch in region.branches.borrow().iter() {
                branch.fall();
            }
        }
    }
}

/// The branches a region holds, in order, those still playing their exits included (mirrors `ReactiveList`'s `ListState`).
///
/// Its branches are never borrowed across user code: a reconcile reads them, releases the borrow to build, and commits in one borrow at the end, so what a build reaches sees the last committed children and a build that panics leaves them standing.
pub(crate) struct Region {
    /// The leading margin between consecutive branches, `0.0` for none.
    gap: f32,
    outgoing: Outgoing,
    branches: RefCell<Vec<Rc<Branch>>>,
    /// Whether the branch or the container it was built in still holds it.
    stands: Cell<bool>,
    reconciling: Cell<bool>,
    /// Branches whose exits finished while a reconcile was building, dropped once it has committed.
    departed: RefCell<Vec<u64>>,
    /// Moved as an exit starts, for what waits on them to follow it.
    started: RwSignal<u64>,
}

impl Region {
    /// The branches on their way out. Reactive over which those are.
    fn leaving(&self) -> Vec<(u64, Departure)> {
        self.started.get();
        self.branches
            .borrow()
            .iter()
            .filter(|branch| branch.departure.is_leaving_now())
            .map(|branch| (branch.key, branch.departure.clone()))
            .collect()
    }

    /// Makes the region hold the branches of `items`. The `first` time, what the region stands in is still being built and hands its container what the region holds with the rest.
    fn reconcile<Item>(
        &self,
        host: &Rc<Host>,
        items: &[Item],
        first: bool,
        keyer: &impl Fn(&Item, usize) -> u64,
        build: &impl Fn(&Item, u64) -> Result<Vec<ChildSlot>, LayoutError>,
        sync: &impl Fn(&Item, u64),
    ) {
        if !self.stands.get() {
            return;
        }
        let building = Building::open(&self.reconciling);
        let old_branches = self.branches.borrow().clone();
        let old_keys: Vec<u64> = old_branches.iter().map(|branch| branch.key).collect();

        // Indexed by key hash so a persisting key reuses its widgets and nodes.
        let (mut old, strays) = index_by_key(old_keys.iter().copied(), old_branches);
        let mut occurrences = Occurrences::new();

        let mut branches: Vec<Rc<Branch>> = Vec::with_capacity(items.len());
        // An item build that panics leaves the committed branches as they were, so the pass frees the items it had already built along with what the failed one left.
        let mut pass = BuildPass::start();
        // Turned back only once every item has built, so a pass that fails leaves a leaving branch leaving.
        let mut returning = Vec::new();
        for (idx, item) in items.iter().enumerate() {
            let key = occurrences.identify(keyer(item, idx));
            // Before the reuse decision, so an item keeping its key sees the value it now carries.
            sync(item, key);
            branches.push(match old.remove(&key) {
                Some(existing) => {
                    returning.push(existing.departure.clone());
                    existing
                }
                None => Branch::build(&mut pass, host, key, !first, || build(item, key))
                    .expect("fragment item build"),
            });
        }
        // What was built may have taken out the branch this region stands in, and what the pass made has nowhere to go.
        if !self.stands.get() {
            return;
        }
        pass.keep();
        for departure in returning {
            departure.come_back();
        }
        if self.outgoing == Outgoing::PlayingTheirExits
            && keep_departures(&old_keys, &mut old, &mut branches)
        {
            self.started.update(|n| *n = n.wrapping_add(1));
        }
        let before = self.branches.replace(branches);
        drop(building);

        Branch::dispose(old.into_values().chain(strays));
        if !first && !holds_the_same(&before, &self.branches.borrow()) {
            host.changed();
        }
        let departed = self.departed.take();
        if !departed.is_empty() {
            self.drop_departed(host, &departed);
        }
    }

    /// Disposes the leaving branches among `done` whose exits have finished. Mid-reconcile it only notes them, since that reconcile is about to commit the branches as they were.
    fn drop_departed(&self, host: &Host, done: &[u64]) {
        if self.reconciling.get() {
            self.departed.borrow_mut().extend_from_slice(done);
            return;
        }
        let gone: Vec<Rc<Branch>> = self
            .branches
            .borrow_mut()
            .extract_if(.., |branch| {
                branch.departure.is_leaving_now() && done.contains(&branch.key)
            })
            .collect();
        if gone.is_empty() {
            return;
        }
        Branch::dispose(gone);
        host.changed();
    }
}

fn holds_the_same(before: &[Rc<Branch>], now: &[Rc<Branch>]) -> bool {
    before.len() == now.len()
        && before
            .iter()
            .zip(now)
            .all(|(before, now)| Rc::ptr_eq(before, now))
}

/// Marks a region's reconcile as building until it drops, including by an unwind.
struct Building<'a>(&'a Cell<bool>);

impl<'a> Building<'a> {
    fn open(reconciling: &'a Cell<bool>) -> Self {
        reconciling.set(true);
        Self(reconciling)
    }
}

impl Drop for Building<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Moves each removed branch that has an exit to play out of `old` and back among `branches`, after the branch it followed, so it leaves from the place it held. Answers whether any exit started.
fn keep_departures(
    old_keys: &[u64],
    old: &mut HashMap<u64, Rc<Branch>>,
    branches: &mut Vec<Rc<Branch>>,
) -> bool {
    let present: HashSet<u64> = branches.iter().map(|branch| branch.key).collect();
    let mut after: HashMap<Option<u64>, Vec<Rc<Branch>>> = HashMap::new();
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
        if !already && !branch.leave() {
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

/// The container every region under it reconciles into, whatever regions it stands in: the container's layout node and its slots in order.
pub(crate) struct Host {
    node: NodeId,
    /// Empty until every slot has built, regions included.
    slots: OnceCell<Vec<Slot>>,
    /// Moved as a region changes what it holds.
    version: RwSignal<u64>,
    /// Whether a region holds what the container has not taken yet.
    behind: Cell<bool>,
}

impl Host {
    fn children(&self) -> Vec<Rc<Child>> {
        let mut children = Vec::new();
        self.walk(&mut |child, _, _| children.push(Rc::clone(child)));
        children
    }

    fn walk(&self, each: &mut impl FnMut(&Rc<Child>, &Cell<f32>, f32)) {
        if let Some(slots) = self.slots.get() {
            walk(slots, 0.0, each);
        }
    }

    /// Says that a region holds other branches than it did, for the container to take them once the change under way has reached every region.
    fn changed(&self) {
        self.behind.set(true);
        self.version.update(|v| *v = v.wrapping_add(1));
    }

    /// Hands the container what its slots and every region among them hold now, in order. A region has no box to carry a gap, so its spacing lies on the boxes, and moves with whichever comes first.
    fn commit(&self) {
        if !self.behind.replace(false) {
            return;
        }
        let mut nodes = Vec::new();
        let mut led = Vec::new();
        self.walk(&mut |child, given, lead| {
            nodes.push(child.node());
            if given.replace(lead) != lead {
                led.push((child.node(), lead));
            }
        });
        let _ = set_children(self.node, &nodes);
        for (node, lead) in led {
            set_leading_margin(node, lead);
        }
    }
}

/// The dynamic child store a container embeds when it holds at least one reactive region. Owns the slots, which the regions fill; the container delegates render/hit-test to it.
pub(crate) struct DynHost(Rc<Host>);

impl DynHost {
    /// `node` is the already-registered container node; `slots` are its children in order.
    pub(crate) fn build(node: NodeId, slots: Vec<ChildSlot>) -> Self {
        let host = Rc::new(Host {
            node,
            slots: OnceCell::new(),
            version: signal(0),
            behind: Cell::new(true),
        });
        let slots = stand(&host, slots);
        let _ = host.slots.set(slots);
        effect({
            let host = Rc::clone(&host);
            move || {
                host.version.get();
                untrack(|| host.commit());
            }
        });
        // A container taken out by the same change a region in it followed is freed with what it holds, and what the region built hangs from nothing until the container takes it.
        on_cleanup({
            let host = Rc::clone(&host);
            move || host.commit()
        });
        Self(host)
    }

    /// The current children's render boundaries, in the order they are painted, those `raised` names last. Subscribes to reconciles so the container's `view()` re-emits the new/reordered set.
    pub(crate) fn child_boundaries(&self, raised: &[NodeId]) -> Vec<RenderNode> {
        self.0.version.get();
        let children = self.0.children();
        crate::layout_item::paint_order(children, raised)
            .into_iter()
            .map(|child| child.segment.boundary())
            .collect()
    }

    /// Dispatch an event to the current children (cheap `Rc`-clone flatten, so hit-testing sees every live item in order).
    pub(crate) fn dispatch(&self, event: &Event) -> EventResult {
        let mut children = Vec::new();
        self.0
            .walk(&mut |child, _, _| children.push(Child::clone(child)));
        dispatch_container_event(&mut children, event)
    }
}

#[cfg(test)]
#[path = "child_host.test.rs"]
mod tests;

#[cfg(test)]
#[path = "child_host.nested.test.rs"]
mod nested_tests;
