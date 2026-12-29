//! [`ReorderGroup`]: items dragged within and between several containers of a [`DragSession`], dropped between items or onto one, with a drop preview, drag-out-to-detach and a keyboard step; a container of a long list builds only the items its scroll shows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::__markup::{
    ChildrenSink, Leased, Markup, MarkupCall, MarkupEach, MarkupVirtual, lease_rows,
};
use telar::{
    Announcement, AreaLayout, Axis, Border, CarriedItem, Children, Chord, ChordModifiers,
    ConsumedKeys, ControlSize, Direction, DragItem, DragSession, DropArea, DropAreaId, DropPlace,
    Handler, KeptHandler, Key, LayoutError, Memo, NamedKey, NodeId, Press, Reactive, ReadSignal,
    Rect, RectStyle, RowAlign, RowItem, RowSource, RowWindow, RwSignal, ShapeStyle, VirtualRows,
    after_settle, chord_pressed,
    focus::{self, FocusId, SetPosition},
    layout_signal, memo, on_cleanup, untrack, use_direction_at,
};

use crate::shared;
use crate::shared::rows::RowKey;
use crate::strings;

/// An item's place: which container, and where in it. As a drop place, `index` counts slots in that container before the move, the frame [`telar::apply_move`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ZonePlace {
    /// Which container: the `zone` number its [`reorder_zone`](crate::reorder_zone) was given.
    pub zone: usize,
    /// Where in that container, counted from 0 as the list reads.
    pub index: usize,
}

impl ZonePlace {
    /// The place at `index` in container `zone`.
    pub fn new(zone: usize, index: usize) -> Self {
        Self { zone, index }
    }
}

/// How a [`ReorderGroup`] shows the gap one of its own items would land in. A drop onto an item highlights that item, and a payload from another widget is always shown with a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, telar::PreviewArg)]
pub enum DropPreview {
    /// A rule between the two items the drop would land between; nothing moves, the item in hand included.
    #[default]
    Line,
    /// The item in hand travels with the pointer, lifted out of its container, and the containers show the order the drop would leave: one room of its size, in the gap under the pointer, or back in the gap it came out of while the pointer is over no gap of the group.
    Gap,
}

/// Where a [`ReorderGroup`] lets an item in hand go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DropReach {
    /// Anywhere the pointer goes: it lands in whichever container or other area of the session is under it, and outside them all it detaches.
    #[default]
    AnyZone,
    /// Along its own container's axis and inside it, landing only there: a single list reordered in place.
    OwnZone,
}

/// Moves the item at `from` into the slot `to` across `zones`, the storage-side twin of a [`ReorderGroup`] drop between two items. Returns whether anything moved.
pub fn apply_zone_move<T>(zones: &mut [Vec<T>], from: ZonePlace, to: ZonePlace) -> bool {
    if from.zone == to.zone {
        return zones
            .get_mut(from.zone)
            .is_some_and(|items| telar::apply_move(items, from.index, to.index));
    }
    if to.zone >= zones.len() || from.index >= zones.get(from.zone).map_or(0, Vec::len) {
        return false;
    }
    let item = zones[from.zone].remove(from.index);
    let target = &mut zones[to.zone];
    target.insert(to.index.min(target.len()), item);
    true
}

/// A container's layout and items, in the coordinates of the content it sits in.
#[derive(Clone)]
struct FrozenZone {
    zone: usize,
    rect: Rect,
    items: Vec<Rect>,
    axis: Axis,
    direction: Direction,
}

/// The box each built item was laid out in, by the hash of its key.
type Boxes = Rc<RefCell<HashMap<u64, ReadSignal<Rect>>>>;

/// What a container lays out: its items, and the room the item in hand stands in.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Laid<K> {
    Item(K),
    Room,
}

impl<K: std::hash::Hash> std::hash::Hash for Laid<K> {
    // An item hashes as its own key, so the rows of a long list stay the rows its caller names, as an anchor does.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Item(key) => key.hash(state),
            Self::Room => "the room of a reorder zone".hash(state),
        }
    }
}

fn hashed<K: std::hash::Hash>(key: &K) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    key.hash(&mut hasher);
    std::hash::Hasher::finish(&hasher)
}

struct Zone {
    area: Cell<Option<DropAreaId>>,
    node: NodeId,
    rect: ReadSignal<Rect>,
    /// Where layout put the box of each item that is built.
    boxes: Boxes,
    /// Where a scroll places every item, built or not, in a container that builds only the ones it shows.
    rows: Option<VirtualRows<u64>>,
    /// The key of every item, hashed, in order, read without tracking.
    keys: Rc<dyn Fn() -> Vec<u64>>,
    count: Reactive<usize>,
    axis: Axis,
    /// What the container last told a reader, through a status of its own: where an item the keyboard stepped landed, or still stands when the step had nowhere to go.
    said: RwSignal<Announcement>,
}

impl Zone {
    fn key_at(&self, index: usize) -> Option<u64> {
        (self.keys)().get(index).copied()
    }

    fn position_of(&self, key: u64) -> Option<usize> {
        (self.keys)().iter().position(|at| *at == key)
    }

    fn freeze(&self, zone: usize) -> FrozenZone {
        let len = self.count.get();
        let items = match &self.rows {
            None => {
                let boxes = self.boxes.borrow();
                (self.keys)()
                    .iter()
                    .take(len)
                    .map(|key| boxes.get(key).map(|rect| rect.peek()).unwrap_or_default())
                    .collect()
            }
            Some(rows) => {
                let list = self.rect.peek();
                rows.spans()
                    .into_iter()
                    .take(len)
                    .map(|(top, height)| Rect::new(list.x, top, list.width, height))
                    .collect()
            }
        };
        FrozenZone {
            zone,
            rect: self.rect.peek(),
            items,
            axis: self.axis,
            direction: use_direction_at(self.node),
        }
    }
}

type Accepts<P> = Rc<dyn Fn(&P, DropPlace<ZonePlace>) -> bool>;
type OnDrop<P> = KeptHandler<fn(P, DropPlace<ZonePlace>)>;
type OnDetach<P> = KeptHandler<fn(P, (f32, f32))>;
type Label = Rc<dyn Fn(ZonePlace) -> String>;
type OnActivate = KeptHandler<fn(ZonePlace)>;

/// What a group asks and tells its caller.
struct Reports<P: 'static> {
    accepts: Option<Accepts<P>>,
    on_drop: Option<OnDrop<P>>,
    on_detach: Option<OnDetach<P>>,
    label: Option<Label>,
    on_activate: Option<OnActivate>,
}

impl<P: 'static> Default for Reports<P> {
    fn default() -> Self {
        Self {
            accepts: None,
            on_drop: None,
            on_detach: None,
            label: None,
            on_activate: None,
        }
    }
}

struct Group<P: Clone + 'static> {
    session: DragSession<P>,
    payload: Rc<dyn Fn(ZonePlace) -> Option<P>>,
    zones: RefCell<Vec<(usize, Rc<Zone>)>>,
    /// Each built item's box with where it stands and its control: what the keyboard is given back to once a step has moved an item.
    items: RefCell<Vec<(NodeId, Place, Option<FocusId>)>>,
    /// The box and the slot of the item last picked up: how the group knows its own item in hand, built or not, while the session carries it from that box.
    picked: Cell<Option<(NodeId, ZonePlace)>>,
    /// The containers as they were when an item of the group was picked up, so the slots the pointer is measured against are the ones the user saw, and a gap the stroke opens cannot move the slot that opened it.
    frozen: RefCell<Rc<Vec<FrozenZone>>>,
    reports: RefCell<Reports<P>>,
    threshold: Cell<f32>,
    drop_preview: Cell<DropPreview>,
    size: Cell<ControlSize>,
    reach: Cell<DropReach>,
}

/// A set of containers, each a [`reorder_zone`](crate::reorder_zone) naming the group, whose items are dragged within and between them, and to and from the other areas of the same [`DragSession`].
///
/// An item carries what `payload` makes of its [`ZonePlace`]. A container takes a payload between two of its items, or onto one where [`accepts`](Self::accepts) allows it, and the group reports the drop through [`on_drop`](Self::on_drop) and writes nothing itself. Alt with an arrow along a container moves the focused item one gap earlier or later (Alt+← and Alt+→ in a row, mirrored right to left; Alt+↑ and Alt+↓ in a column), and Alt+Home and Alt+End to its container's first or last gap, reported the same way, and each step tells a reader the place the item lands in through its container's status, or the place it still stands in when the step has nowhere to go; while the pointer carries an item, they do nothing. An item keeps exactly these chords from a host that shares the keyboard, both arrows of a row whichever way it is written, so a document does not also go through its history or to its home page on them. A click or Enter on an item is the caller's through [`on_activate`](Self::on_activate); the group takes no other key, so Space and the bare arrows stay the caller's, and Enter too without it.
///
/// The options are read as each container is built, so they are set before the first container.
pub struct ReorderGroup<P: Clone + 'static>(Rc<Group<P>>);

impl<P: Clone + 'static> Clone for ReorderGroup<P> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<P: Clone + 'static> ReorderGroup<P> {
    /// A group whose items are carried in `session`, each as what `payload` makes of its slot. An item whose payload is `None` stays where it is, from the pointer and the keyboard: a heading among the items of a list, which a drop still lands before, after or onto as [`accepts`](Self::accepts) says.
    pub fn new(
        session: &DragSession<P>,
        payload: impl Fn(ZonePlace) -> Option<P> + 'static,
    ) -> Self {
        Self(Rc::new(Group {
            session: session.clone(),
            payload: Rc::new(payload),
            zones: RefCell::new(Vec::new()),
            items: RefCell::new(Vec::new()),
            picked: Cell::new(None),
            frozen: RefCell::new(Rc::new(Vec::new())),
            reports: RefCell::default(),
            threshold: Cell::new(4.0),
            drop_preview: Cell::new(DropPreview::default()),
            size: Cell::new(ControlSize::Regular),
            reach: Cell::new(DropReach::default()),
        }))
    }

    /// Whether a payload may land at a place in the group. Without it every gap takes any payload and no item takes one onto it. Either way an item is never dropped onto itself, and under [`DropReach::OwnZone`] nothing lands outside the container it came from.
    pub fn accepts(self, accepts: impl Fn(&P, DropPlace<ZonePlace>) -> bool + 'static) -> Self {
        self.0.reports.borrow_mut().accepts = Some(Rc::new(accepts));
        self
    }

    /// Told what landed where. An item put back in the gap it came out of is not reported.
    pub fn on_drop(self, on_drop: impl Fn(P, DropPlace<ZonePlace>) + 'static) -> Self {
        self.0.reports.borrow_mut().on_drop = Some(KeptHandler::from(on_drop));
        self
    }

    /// Lets an item dropped over no area that accepts it leave the group, told where it was dropped in surface coordinates.
    pub fn on_detach(self, on_detach: impl Fn(P, (f32, f32)) + 'static) -> Self {
        self.0.reports.borrow_mut().on_detach = Some(KeptHandler::from(on_detach));
        self
    }

    /// What an item is called, shown beside the pointer while it is carried: what keeps a payload readable once it has left the container that clips its item.
    pub fn label(self, label: impl Fn(ZonePlace) -> String + 'static) -> Self {
        self.0.reports.borrow_mut().label = Some(Rc::new(label));
        self
    }

    /// Told which item a click or Enter opened: a press that never traveled past the drag threshold, or Enter on the focused item. Without it the group takes neither, and Enter stays with whatever is around it.
    pub fn on_activate(self, on_activate: impl Fn(ZonePlace) + 'static) -> Self {
        self.0.reports.borrow_mut().on_activate = Some(KeptHandler::from(on_activate));
        self
    }

    /// How far the pointer travels before a press on an item is a drag rather than a click on it.
    pub fn drag_threshold(self, px: f32) -> Self {
        self.0.threshold.set(px.max(0.0));
        self
    }

    /// How large the items are drawn: their padding and their least height, as a list's rows of that size.
    pub fn size(self, size: ControlSize) -> Self {
        self.0.size.set(size);
        self
    }

    /// How the gap an item in hand would land in is shown. [`DropPreview::Line`] by default.
    pub fn drop_preview(self, preview: DropPreview) -> Self {
        self.0.drop_preview.set(preview);
        self
    }

    /// Where an item in hand may go. [`DropReach::AnyZone`] by default.
    pub fn reach(self, reach: DropReach) -> Self {
        self.0.reach.set(reach);
        self
    }

    /// Where in the group the payload in hand would land, reactively: `None` with nothing in hand or while it would land anywhere else.
    pub fn target(&self) -> Option<DropPlace<ZonePlace>> {
        self.0.target()
    }

    /// Which item of the group is in hand, reactively.
    pub fn carried(&self) -> Option<ZonePlace> {
        self.0.carried()
    }

    /// Makes the box `node` the one container `lane` stands in, announced through `said`, and an area of the session, for as long as the owner asking stands.
    pub(crate) fn register<K: RowKey>(
        &self,
        lane: &Lane<K>,
        node: NodeId,
        said: RwSignal<Announcement>,
    ) {
        let Some(rect) = layout_signal(node) else {
            return;
        };
        let items = lane.items;
        let zone = Rc::new(Zone {
            area: Cell::new(None),
            node,
            rect,
            boxes: Rc::clone(&lane.boxes),
            rows: lane.window.as_ref().map(|window| window.rows.rekeyed()),
            keys: Rc::new(move || untrack(|| items.get()).iter().map(hashed).collect()),
            count: Reactive::of(move || items.get().len()),
            axis: lane.axis,
            said,
        });
        self.0.register(lane.zone, Rc::clone(&zone));
        let area = self.0.session.area(self.0.area(node, lane.zone, lane.axis));
        zone.area.set(Some(area));
    }

    /// What container `lane` lays out: its items, and the room for the item in hand when it stands there. Read reactively.
    pub(crate) fn laid_out<K: RowKey>(&self, lane: &Lane<K>) -> Vec<Laid<K>> {
        let mut laid: Vec<Laid<K>> = lane.items.get().into_iter().map(Laid::Item).collect();
        if let Some(room) = self.0.room().filter(|room| room.zone == lane.zone) {
            laid.insert(room.index.min(laid.len()), Laid::Room);
        }
        laid
    }

    /// The size of the item in hand as it stood when it was picked up.
    pub(crate) fn lifted_size(&self) -> (f32, f32) {
        self.0.lifted_size()
    }

    /// Where the rule marking the gap a payload would land in is drawn in container `zone`, its items `gap` apart, while the containers make no room for the payload there. Read reactively.
    pub(crate) fn rule(&self, zone: usize, gap: f32) -> Option<Rect> {
        if self.0.lifted().is_some() {
            return None;
        }
        match self.0.target()? {
            DropPlace::Between(to) if to.zone == zone => {
                Some(rule_at(&self.0.measured(zone)?, to.index, gap))
            }
            _ => None,
        }
    }
}

/// One container of a [`ReorderGroup`] as what it lays out reads it: which it is, the way its items run, the keys of its items, followed reactively, what each one shows, and how a `virtual` loop windows them.
pub(crate) struct Lane<K: 'static> {
    zone: usize,
    pub(crate) axis: Axis,
    /// Whether the items wrap onto further lines, which an item kept to its own container is carried across.
    wraps: bool,
    items: Reactive<Vec<K>>,
    listed: Rc<RefCell<HashMap<K, Leased<ItemDecl<K>>>>>,
    boxes: Boxes,
    pub(crate) window: Option<RowWindow<K>>,
}

impl<K: 'static> Clone for Lane<K> {
    fn clone(&self) -> Self {
        Self {
            items: self.items,
            listed: Rc::clone(&self.listed),
            boxes: Rc::clone(&self.boxes),
            window: self.window.clone(),
            ..*self
        }
    }
}

impl<K: RowKey> Lane<K> {
    /// Container `zone`, holding the items `children` declares as their loops read them, along `axis`, `wraps` where they run on into further lines.
    pub(crate) fn of(
        children: &ReorderItems<K>,
        zone: usize,
        axis: Axis,
        wraps: bool,
    ) -> Result<Self, LayoutError> {
        let mut sink = ReorderSink {
            loops: Vec::new(),
            window: None,
        };
        if let Some(recipe) = &children.0 {
            recipe(&mut sink)?;
        }
        let ReorderSink { loops, window } = sink;
        let refused = match window {
            Some(_) if axis == Axis::Horizontal => Some(
                "reorder zone: a `virtual` loop runs down its scroll, so its container is `vertical`",
            ),
            Some(_) if wraps => Some(
                "reorder zone: a `virtual` loop runs down its scroll on one line, so its container does not take `wrap_items`",
            ),
            _ => None,
        };
        if let Some(why) = refused {
            return Err(LayoutError::Engine(why.into()));
        }
        let listed: Rc<RefCell<HashMap<K, Leased<ItemDecl<K>>>>> = Rc::default();
        let keys = {
            let listed = Rc::clone(&listed);
            memo(move || {
                let items: Vec<_> = loops.iter().flat_map(Memo::get).collect();
                let keys: Vec<K> = items.iter().map(|item| item.key.clone()).collect();
                *listed.borrow_mut() = keys.iter().cloned().zip(items).collect();
                keys
            })
        };
        Ok(Self {
            zone,
            axis,
            wraps,
            items: Reactive::of(move || keys.get()),
            listed,
            boxes: Rc::default(),
            window,
        })
    }

    /// The space between two items: none in a container of a `virtual` loop, whose rows stack as they come.
    pub(crate) fn gap(&self, gap: f32) -> f32 {
        match self.is_windowed() {
            true => 0.0,
            false => gap,
        }
    }

    /// How tall every item stands, in a container whose rows all stand as tall.
    pub(crate) fn height(&self) -> Option<f32> {
        self.window.as_ref()?.rows.row_height()
    }

    /// Whether only the items the scroll shows are built, so that each says where it stands among them all: a reader cannot count the items that are not built.
    pub(crate) fn is_windowed(&self) -> bool {
        self.window.is_some()
    }

    fn count(&self) -> usize {
        self.items.get().len()
    }

    /// The place of the item at `index` among them all.
    pub(crate) fn position(&self, index: usize) -> SetPosition {
        let count = self.count().max(index + 1);
        SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::MIN.saturating_add(u32::try_from(index).unwrap_or(u32::MAX - 1)),
            size: NonZeroU32::new(u32::try_from(count).unwrap_or(u32::MAX))
                .unwrap_or(NonZeroU32::MAX),
        }
    }

    /// What the item named `id` shows, its reading kept for as long as the owner asking stands.
    pub(crate) fn content(&self, id: &K) -> Result<Children, LayoutError> {
        let item = self.listed.borrow().get(id).cloned().ok_or_else(|| {
            LayoutError::Engine("reorder zone: an item's key is no longer listed".into())
        })?;
        let content = item.content;
        on_cleanup(move || drop(item));
        Ok(content)
    }

    /// Where the item named `id` stands now, read through the keys of the container, so an item kept across a move knows its new place.
    fn place_of(&self, id: K) -> Place {
        let (zone, items) = (self.zone, self.items);
        Rc::new(move || {
            let at = items.get().iter().position(|item| *item == id);
            ZonePlace::new(zone, at.unwrap_or_default())
        })
    }
}

/// An item of a container, as the box it stands in reads it.
pub(crate) struct Held<P: Clone + 'static> {
    group: Rc<Group<P>>,
    place: Place,
    node: RwSignal<Option<NodeId>>,
    axis: Axis,
    wraps: bool,
}

impl<P: Clone + 'static> Clone for Held<P> {
    fn clone(&self) -> Self {
        Self {
            group: Rc::clone(&self.group),
            place: Rc::clone(&self.place),
            ..*self
        }
    }
}

impl<P: Clone + 'static> Held<P> {
    /// The item named `id` of `lane`, laid out in the box `node` is told of.
    pub(crate) fn new<K: RowKey>(
        group: ReorderGroup<P>,
        lane: &Lane<K>,
        id: K,
        node: RwSignal<Option<NodeId>>,
    ) -> Self {
        Self {
            group: group.0,
            place: lane.place_of(id),
            node,
            axis: lane.axis,
            wraps: lane.wraps,
        }
    }

    /// Makes the box `node`, focused through `control`, the one the item stands in, for as long as the owner asking stands.
    pub(crate) fn join<K: RowKey>(
        &self,
        lane: &Lane<K>,
        id: &K,
        node: NodeId,
        control: Option<FocusId>,
    ) {
        let hash = hashed(id);
        if let Some(rect) = layout_signal(node) {
            lane.boxes.borrow_mut().insert(hash, rect);
        }
        let place = Rc::clone(&self.place);
        self.group.items.borrow_mut().push((node, place, control));
        let (group, boxes) = (Rc::downgrade(&self.group), Rc::downgrade(&lane.boxes));
        on_cleanup(move || {
            if let Some(boxes) = boxes.upgrade() {
                boxes.borrow_mut().remove(&hash);
            }
            if let Some(group) = group.upgrade() {
                group.items.borrow_mut().retain(|(at, _, _)| *at != node);
            }
        });
    }

    /// Where it stands now, read reactively.
    pub(crate) fn slot(&self) -> ZonePlace {
        (self.place)()
    }

    pub(crate) fn size(&self) -> ControlSize {
        self.group.size.get()
    }

    /// The size it stood at, while it is lifted out of its container, so the container closes over it. Read reactively.
    pub(crate) fn lifted(&self) -> Option<(f32, f32)> {
        (self.group.lifted()? == self.slot()).then(|| self.group.lifted_size())
    }

    /// How far from `laid`, where it is laid out, it is drawn: with the pointer while it is lifted out of its container, and not at all otherwise.
    pub(crate) fn travel(&self, laid: Rect) -> (f32, f32) {
        let slot = self.slot();
        if self.group.lifted() != Some(slot) {
            return (0.0, 0.0);
        }
        self.group.session.travel().map_or((0.0, 0.0), |(dx, dy)| {
            let was = self.group.measured_item(slot).unwrap_or(laid);
            (was.x + dx - laid.x, was.y + dy - laid.y)
        })
    }

    /// `style`, washed and framed while what the pointer carries would land onto the item.
    pub(crate) fn framed(&self, style: RectStyle) -> RectStyle {
        match self.group.target() == Some(DropPlace::Inside(self.slot())) {
            true => style
                .with_fill(shared::held_wash())
                .with_border(Border::uniform(
                    shared::accent(),
                    shared::border_width_strong(),
                )),
            false => style,
        }
    }

    /// The keys it keeps: those that step it, and Enter where the caller takes it.
    pub(crate) fn keys(&self) -> ConsumedKeys {
        let steps = Step::chords(self.axis);
        match self.group.reports.borrow().on_activate {
            Some(_) => steps | ConsumedKeys::ENTER,
            None => steps,
        }
    }

    pub(crate) fn step_key(&self, key: &Key) -> bool {
        let direction = self.node.peek().map(use_direction_at).unwrap_or_default();
        self.group.step_key(self.slot(), self.axis, direction, key)
    }

    /// What a click or Enter runs, where the caller takes it.
    pub(crate) fn activation(&self) -> Option<Handler<fn(Press)>> {
        let on_activate = self.group.reports.borrow().on_activate.clone()?;
        let place = Rc::clone(&self.place);
        Some(Handler::from(move |_: Press| on_activate.run(place())))
    }

    /// Whether the group names what it carries.
    pub(crate) fn is_named(&self) -> bool {
        self.group.reports.borrow().label.is_some()
    }

    /// The name of what is carried, while it is this item. Read reactively.
    pub(crate) fn label(&self) -> Option<Arc<str>> {
        (self.group.carried()? == self.slot())
            .then(|| self.group.session.label())
            .flatten()
    }

    /// Where the pointer carrying anything is, read reactively.
    pub(crate) fn pointer(&self) -> Option<(f32, f32)> {
        self.group.session.pointer()
    }

    /// The item as its session carries it.
    pub(crate) fn carried(&self) -> CarriedItem {
        let group = &self.group;
        let mut item = DragItem::new({
            let held = self.clone();
            move || {
                let slot = held.slot();
                let payload = (held.group.payload)(slot)?;
                held.group.freeze();
                held.group.picked.set(Some((held.node.peek()?, slot)));
                Some(payload)
            }
        })
        .threshold(group.threshold.get());
        let reports = group.reports.borrow();
        if let Some(label) = reports.label.clone() {
            let place = Rc::clone(&self.place);
            item = item.label(move || label(place()));
        }
        if let Some(on_detach) = reports.on_detach.clone() {
            item = item.on_detach(move |payload, at| on_detach.run(payload, at));
        }
        if group.reach.get() == DropReach::OwnZone {
            let held = self.clone();
            item = item.within(move || held.group.bounds(held.slot()));
            if !self.wraps {
                item = item.along(self.axis);
            }
        }
        CarriedItem::new(group.session.clone(), item)
    }
}

/// Where an item stands now, read through the keys of its container.
type Place = Rc<dyn Fn() -> ZonePlace>;

impl<P: Clone + 'static> Group<P> {
    fn register(self: &Rc<Self>, index: usize, zone: Rc<Zone>) {
        self.zones.borrow_mut().push((index, Rc::clone(&zone)));
        let group = Rc::downgrade(self);
        on_cleanup(move || {
            if let Some(group) = group.upgrade() {
                group
                    .zones
                    .borrow_mut()
                    .retain(|(_, registered)| !Rc::ptr_eq(registered, &zone));
            }
        });
    }

    /// Container `zone`, laid out in `node`, as an area of the session.
    fn area(self: &Rc<Self>, node: NodeId, zone: usize, axis: Axis) -> DropArea<P> {
        let accepts = {
            let group = Rc::clone(self);
            move |payload: &P, place: DropPlace<usize>| {
                group.admits(
                    group.carried(),
                    payload,
                    place.map(|index| ZonePlace::new(zone, index)),
                )
            }
        };
        let on_drop = {
            let group = Rc::clone(self);
            move |payload: P, place: DropPlace<usize>| {
                group.report(
                    group.carried(),
                    payload,
                    place.map(|index| ZonePlace::new(zone, index)),
                )
            }
        };
        let group = Rc::clone(self);
        DropArea::new(node, axis, accepts, on_drop).layout(move || {
            group
                .measured(zone)
                .map(|measured| AreaLayout {
                    bounds: measured.rect,
                    items: measured.items,
                })
                .unwrap_or_default()
        })
    }

    fn freeze(&self) {
        let frozen = self
            .zones
            .borrow()
            .iter()
            .map(|(index, zone)| zone.freeze(*index))
            .collect();
        *self.frozen.borrow_mut() = Rc::new(frozen);
    }

    /// The group's own item in hand, reactively: known by the box the session carries it from, which a container that builds only what its scroll shows may have dropped since.
    fn carried(&self) -> Option<ZonePlace> {
        let from = self.session.carried_from()?;
        self.picked
            .get()
            .filter(|(node, _)| *node == from)
            .map(|(_, slot)| slot)
    }

    fn zone(&self, zone: usize) -> Option<Rc<Zone>> {
        self.zones
            .borrow()
            .iter()
            .find(|(index, _)| *index == zone)
            .map(|(_, zone)| Rc::clone(zone))
    }

    /// Gives focus to the item the keyboard stepped once the caller has moved it: wherever the caller's update put the item whose key hashes to `key`, which may be further than one slot from where it was, as when the items under a heading move with it, or at `landed`, where the step put it, while no item has that key.
    fn follow_step(self: &Rc<Self>, key: Option<u64>, landed: ZonePlace) {
        let group = Rc::downgrade(self);
        after_settle(move || {
            let Some(group) = group.upgrade() else {
                return;
            };
            let slot = key
                .and_then(|key| group.keyed(key, landed.zone))
                .unwrap_or(landed);
            group.say_where(slot);
            group.focus_at(slot);
        });
    }

    /// Tells a reader where the item the keyboard stepped stands now, `slot`, through its container's status: the item keeps focus where it goes, so a reader hears nothing else of the step.
    fn say_where(&self, slot: ZonePlace) {
        let Some(zone) = self.zone(slot.zone) else {
            return;
        };
        let position = (slot.index + 1).to_string();
        let count = zone.count.get().to_string();
        let words = strings::text_with(
            strings::POSITION_OF,
            &[("position", &position), ("count", &count)],
        );
        zone.said.update(|said| said.say(words));
    }

    /// Where the item whose key hashes to `key` stands now among the containers of keyed items, looked for in container `first` before the others.
    fn keyed(&self, key: u64, first: usize) -> Option<ZonePlace> {
        let mut zones = self.zones.borrow().clone();
        zones.sort_by_key(|(index, _)| *index != first);
        zones
            .iter()
            .find_map(|(index, zone)| zone.position_of(key).map(|at| ZonePlace::new(*index, at)))
    }

    /// Gives focus to the item that stands at `slot`, once the move that put something there has been built.
    /// In a container that builds only what its scroll shows, the item is brought into view first, so that it is built to be given focus.
    fn focus_at(self: &Rc<Self>, slot: ZonePlace) {
        let rows = self.zone(slot.zone).and_then(|zone| zone.rows.clone());
        if let Some(rows) = rows {
            rows.go_to_index(slot.index, RowAlign::Nearest, 0.0);
        }
        let group = Rc::downgrade(self);
        after_settle(move || {
            let Some(group) = group.upgrade() else {
                return;
            };
            let id = group
                .items
                .borrow()
                .iter()
                .find(|(_, at, _)| untrack(|| at()) == slot)
                .and_then(|(_, _, id)| *id);
            if let Some(id) = id {
                focus::request(id);
            }
        });
    }

    fn target(&self) -> Option<DropPlace<ZonePlace>> {
        let (area, place) = self.session.over()?;
        let zone = self
            .zones
            .borrow()
            .iter()
            .find(|(_, zone)| zone.area.get() == Some(area))
            .map(|(index, _)| *index)?;
        Some(place.map(|index| ZonePlace::new(zone, index)))
    }

    /// Container `zone` as the pointer is measured against it: as it was when the group's own item in hand was picked up, or as it is now.
    fn measured(&self, zone: usize) -> Option<FrozenZone> {
        if self.carried().is_some()
            && let Some(frozen) = self
                .frozen
                .borrow()
                .iter()
                .find(|frozen| frozen.zone == zone)
        {
            return Some(frozen.clone());
        }
        let zones = self.zones.borrow();
        let (_, live) = zones.iter().find(|(index, _)| *index == zone)?;
        Some(live.freeze(zone))
    }

    fn measured_item(&self, slot: ZonePlace) -> Option<Rect> {
        self.measured(slot.zone)?.items.get(slot.index).copied()
    }

    /// Whether `payload`, carried from `from` when it is an item of the group, may land at `place`.
    fn admits(&self, from: Option<ZonePlace>, payload: &P, place: DropPlace<ZonePlace>) -> bool {
        if self.reach.get() == DropReach::OwnZone
            && from.is_none_or(|from| from.zone != place.at().zone)
        {
            return false;
        }
        if from.is_some_and(|from| place == DropPlace::Inside(from)) {
            return false;
        }
        let accepts = self.reports.borrow().accepts.clone();
        match accepts {
            Some(accepts) => accepts(payload, place),
            None => matches!(place, DropPlace::Between(_)),
        }
    }

    /// Tells the caller `payload` landed at `place`, unless it is an item of the group put back in the gap it came out of.
    fn report(&self, from: Option<ZonePlace>, payload: P, place: DropPlace<ZonePlace>) {
        if let (Some(from), DropPlace::Between(to)) = (from, place)
            && to.zone == from.zone
            && (to.index == from.index || to.index == from.index + 1)
        {
            return;
        }
        let on_drop = self.reports.borrow().on_drop.clone();
        if let Some(on_drop) = on_drop {
            on_drop.run(payload, place);
        }
    }

    /// Moves the item at `slot` of a container running along `axis` as `key` asks, if it asks for a step: Alt with an arrow along the axis one gap earlier or later, the horizontal arrows mirrored right to left, and Alt with Home or End to its container's first or last gap. A step with nowhere to go, at an end of the list, tells a reader again where the item stands, so the key is heard to have arrived. An item in the pointer's hand is left to the pointer.
    fn step_key(
        self: &Rc<Self>,
        slot: ZonePlace,
        axis: Axis,
        direction: Direction,
        key: &Key,
    ) -> bool {
        let Some(step) = Step::asked(axis, direction, key) else {
            return false;
        };
        if self.session.carried_from().is_some() {
            return true;
        }
        let Some(payload) = (self.payload)(slot) else {
            return false;
        };
        if let Some(to) = self.stepped(slot, step, &payload) {
            let key = self
                .zone(slot.zone)
                .and_then(|zone| zone.key_at(slot.index));
            self.report(Some(slot), payload, DropPlace::Between(to));
            let landed = match to.zone == slot.zone && to.index > slot.index {
                true => ZonePlace::new(to.zone, to.index - 1),
                false => to,
            };
            self.follow_step(key, landed);
        } else {
            self.say_where(slot);
        }
        true
    }

    /// The gap `step` reaches from the one `from` stands in, in reading order across the containers it may reach, passing over the gaps it is refused and the one just after it, which is where it already is.
    fn stepped(&self, from: ZonePlace, step: Step, payload: &P) -> Option<ZonePlace> {
        let mut zones: Vec<(usize, usize)> = self
            .zones
            .borrow()
            .iter()
            .filter(|(index, _)| self.reach.get() == DropReach::AnyZone || *index == from.zone)
            .map(|(index, zone)| (*index, zone.count.get()))
            .collect();
        zones.sort_by_key(|(index, _)| *index);
        let gaps: Vec<ZonePlace> = zones
            .into_iter()
            .flat_map(|(zone, len)| (0..=len).map(move |index| ZonePlace::new(zone, index)))
            .filter(|slot| *slot != ZonePlace::new(from.zone, from.index + 1))
            .filter(|slot| {
                *slot == from || self.admits(Some(from), payload, DropPlace::Between(*slot))
            })
            .collect();
        let own = || gaps.iter().filter(|slot| slot.zone == from.zone);
        let to = match step {
            Step::By(by) => {
                let at = gaps.iter().position(|slot| *slot == from)?;
                gaps.get(at.checked_add_signed(by)?).copied()
            }
            Step::First => own().next().copied(),
            Step::Last => own().next_back().copied(),
        };
        to.filter(|to| *to != from)
    }

    /// The box an item of `slot` may be carried in under [`DropReach::OwnZone`]: its container, in the space the item is laid out in.
    ///
    /// Read off the frozen container once a stroke is running: a gap moves the items and grows the live box, which would move the clamped point, which moves the gap, and at the edge the item would swap with its neighbor for ever on a pointer standing still.
    fn bounds(&self, slot: ZonePlace) -> Rect {
        self.measured(slot.zone)
            .map(|zone| zone.rect)
            .unwrap_or_default()
    }

    /// The group's own item in hand under [`DropPreview::Gap`], which travels with the pointer lifted out of its container, reactively.
    fn lifted(&self) -> Option<ZonePlace> {
        match self.drop_preview.get() {
            DropPreview::Gap => self.carried(),
            DropPreview::Line => None,
        }
    }

    /// The one gap the containers make room in for the item lifted out of them, reactively: the gap of the group the pointer would drop it in, or the one it came out of while it would land in none.
    fn room(&self) -> Option<ZonePlace> {
        let from = self.lifted()?;
        match self.target() {
            Some(DropPlace::Between(to)) => Some(to),
            _ => Some(from),
        }
    }

    /// The size of the item in hand as it stood when it was picked up.
    fn lifted_size(&self) -> (f32, f32) {
        untrack(|| self.lifted().and_then(|from| self.measured_item(from)))
            .map_or((0.0, 0.0), |rect| (rect.width, rect.height))
    }
}

/// Where the keyboard asks the focused item to go.
#[derive(Clone, Copy)]
enum Step {
    /// That many gaps later, or earlier where negative.
    By(isize),
    First,
    Last,
}

impl Step {
    /// The chords that ask a step of an item in a container running along `axis`, both arrows of a row whichever way it is written, which the item keeps from the host.
    fn chords(axis: Axis) -> ConsumedKeys {
        let arrows = match axis {
            Axis::Vertical => ConsumedKeys::VERTICAL_ARROWS,
            Axis::Horizontal => ConsumedKeys::HORIZONTAL_ARROWS,
        };
        arrows.with(ConsumedKeys::EDGES).chord(ChordModifiers::ALT)
    }

    /// The step `key` asks of an item in a container running along `axis` and read in `direction`, if any.
    fn asked(axis: Axis, direction: Direction, key: &Key) -> Option<Self> {
        let alt = |named| chord_pressed(&Chord::new(Key::Named(named)).with_alt(), key);
        let forward = direction != Direction::Rtl;
        let (earlier, later) = match (axis, forward) {
            (Axis::Vertical, _) => (NamedKey::ArrowUp, NamedKey::ArrowDown),
            (Axis::Horizontal, true) => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
            (Axis::Horizontal, false) => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
        };
        if alt(earlier) {
            Some(Self::By(-1))
        } else if alt(later) {
            Some(Self::By(1))
        } else if alt(NamedKey::Home) {
            Some(Self::First)
        } else if alt(NamedKey::End) {
            Some(Self::Last)
        } else {
            None
        }
    }
}

/// Where the rule marking gap `index` of `zone` is drawn: across the line of items the gap is on, midway between the items beside it, or half the container's `gap` past the one it ends the line at, in the direction the line is read.
fn rule_at(zone: &FrozenZone, index: usize, gap: f32) -> Rect {
    let axis = zone.axis;
    let items = &zone.items;
    let lines = telar::item_lines(items, axis);
    let line = lines
        .iter()
        .find(|line| line.contains(&index))
        .or(lines.last())
        .cloned()
        .unwrap_or_default();
    let reversed = axis == Axis::Horizontal && zone.direction == Direction::Rtl;
    let near = |rect: &Rect| axis.of((rect.x, rect.y));
    let far = |rect: &Rect| axis.of((rect.x + rect.width, rect.y + rect.height));
    let leading = |rect: &Rect| if reversed { far(rect) } else { near(rect) };
    let trailing = |rect: &Rect| if reversed { near(rect) } else { far(rect) };
    let onward = if reversed { -1.0 } else { 1.0 };
    let before = index
        .checked_sub(1)
        .filter(|before| line.contains(before))
        .map(|before| items[before]);
    let after = items.get(index).filter(|_| line.contains(&index));
    let along = match (before, after) {
        (None, None) => leading(&zone.rect),
        (None, Some(first)) => leading(first) - onward * gap / 2.0,
        (Some(last), None) => trailing(&last) + onward * gap / 2.0,
        (Some(before), Some(after)) => (trailing(&before) + leading(after)) / 2.0,
    };
    let across = axis.across();
    let spans = match line.is_empty() {
        true => vec![zone.rect],
        false => items[line].to_vec(),
    };
    let from = spans
        .iter()
        .map(|rect| across.of((rect.x, rect.y)))
        .fold(f32::INFINITY, f32::min);
    let to = spans
        .iter()
        .map(|rect| across.of((rect.x + rect.width, rect.y + rect.height)))
        .fold(f32::NEG_INFINITY, f32::max);
    let thickness = shared::focus_ring_width();
    let along = along - thickness / 2.0;
    match axis {
        Axis::Horizontal => Rect::new(along, from, thickness, to - from),
        Axis::Vertical => Rect::new(from, along, to - from, thickness),
    }
}

/// An item of a loop: its key, and what it shows, built over a reading of the item each time it is shown.
struct ItemDecl<K> {
    key: K,
    content: Children,
}

/// One loop's items, each kept while its key is there and for as long as it is built.
type Items<K> = Memo<Vec<Leased<ItemDecl<K>>>>;

type Recipe<K> = dyn Fn(&mut ReorderSink<K>) -> Result<(), LayoutError>;

/// The items of a [`reorder_zone`](crate::reorder_zone) or a [`reorderable`](crate::reorderable), keyed by `K`, as its markup declares them: the rows of its `for … key` loops, each built only once its key is there and kept under it while it moves.
///
/// Written in a `.rsx`, they are a loop:
///
/// ```text
/// reorder_zone group:board zone:0 label:"To do"
///     for card in $todo key card.id
///         card_tile card:(card.clone())
/// ```
///
/// An item written outside a loop has no key to be kept under while it moves, so it is refused where it is written:
///
/// ```compile_fail
/// use telar::{Container, LayoutStyle};
/// use telar::__markup::{MarkupCall, markup};
/// use telar_components::ReorderItems;
///
/// let items: ReorderItems<u32> = markup(|list| {
///     MarkupCall::call(list, LayoutStyle::new(), |style| Container::new(style, Vec::new()))
/// });
/// ```
///
/// A `virtual` loop is all its container holds, the rows it windows being the container's items, so one written beside anything else is refused where it is written:
///
/// ```compile_fail
/// use telar::__markup::{MarkupVirtualBeside, markup};
/// use telar_components::ReorderItems;
///
/// fn takes_a_loop_beside_others(_: &mut impl MarkupVirtualBeside) {}
///
/// let items: ReorderItems<u32> = markup(|list| {
///     takes_a_loop_beside_others(list);
///     Ok(())
/// });
/// ```
pub struct ReorderItems<K: 'static>(Option<Rc<Recipe<K>>>);

impl<K: 'static> Default for ReorderItems<K> {
    /// No items.
    fn default() -> Self {
        Self(None)
    }
}

impl<K: 'static> Clone for ReorderItems<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: RowKey> Markup for ReorderItems<K> {
    type Sink = ReorderSink<K>;

    fn from_recipe(
        recipe: impl Fn(&mut ReorderSink<K>) -> Result<(), LayoutError> + 'static,
    ) -> Self {
        Self(Some(Rc::new(recipe)))
    }
}

/// What the markup of a [`reorder_zone`](crate::reorder_zone) or a [`reorderable`](crate::reorderable) declares its items into: the loops that write them. It leaves out [`MarkupVirtualBeside`](telar::__markup::MarkupVirtualBeside), so a `virtual` loop is the only thing it holds.
pub struct ReorderSink<K: 'static> {
    loops: Vec<Items<K>>,
    window: Option<RowWindow<K>>,
}

impl<K: RowKey> ReorderSink<K> {
    fn list<T: RowItem>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
    ) {
        let (key, row) = (Rc::new(key), Rc::new(row));
        let named = Rc::clone(&key);
        self.loops.push(lease_rows(
            source,
            move |item| key(item),
            move |item| {
                let row = Rc::clone(&row);
                ItemDecl {
                    key: item.with(|item| named(item)),
                    content: Children::one(move || ChildrenSink::row_item(|sink| row(sink, item))),
                }
            },
        ));
    }
}

impl<K: RowKey> MarkupEach<K> for ReorderSink<K> {
    type Row = ChildrenSink;

    fn each<T: RowItem>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _: f32,
    ) -> Result<(), LayoutError> {
        self.list(source, key, row);
        Ok(())
    }
}

impl<K: RowKey> MarkupVirtual<K> for ReorderSink<K> {
    type Row = ChildrenSink;

    fn windowed<T: RowItem>(
        &mut self,
        window: RowWindow<K>,
        source: impl RowSource<T>,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.window = Some(window);
        self.list(move || source.lend(<[T]>::to_vec), key, row);
        Ok(())
    }
}

/// What the markup of a [`reorder_zone`](crate::reorder_zone) or a [`reorderable`](crate::reorderable) may write outside a loop: nothing, since an item is kept under its key while it moves.
#[diagnostic::on_unimplemented(
    message = "an item of a reorderable list is written outside a `for … key` loop",
    label = "not inside a loop",
    note = "a reorderable list keeps each item under its key while it moves: write its items as the rows of a `for … key` loop over what the list holds"
)]
pub trait ReorderPart {}

impl<K: RowKey, P: ReorderPart, Made> MarkupCall<P, Made> for ReorderSink<K> {
    fn call(
        &mut self,
        _: P,
        _: impl Fn(P) -> Result<Made, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "reorder_zones.test.rs"]
mod tests;

#[cfg(test)]
#[path = "reorder_zones.room.test.rs"]
mod room_tests;
