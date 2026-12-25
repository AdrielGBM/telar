//! [`ReorderGroup`]: items dragged within and between several containers of a [`DragSession`], dropped between items or onto one, with a drop preview, drag-out-to-detach and a keyboard step; a container of a long list builds only the items its scroll shows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;

use telar::__markup::{ChildrenSink, Markup, MarkupCall, MarkupEach, MarkupVirtual};
use telar::{
    Accessible, AlignItems, Announcement, AreaLayout, Axis, Border, BorderRadius, Chord,
    ChordModifiers, Color, ConsumedKeys, Container, ControlSize, Direction, DragItem, DragSession,
    DropArea, DropAreaId, DropPlace, Handler, Key, LayoutError, LayoutItem, LayoutStyle, NamedKey,
    NodeId, Props, Reactive, ReactiveList, ReadSignal, Rect, RectStyle, RowItem, RowWindow,
    RwSignal, ShapeStyle, StyledContainer, Transform, VirtualList, VirtualRows, after_settle,
    box_item, chord_pressed, effect,
    focus::{self, FocusId, Role, SetPosition},
    layout_signal, memo, on_cleanup, signal, untrack, use_direction_at,
};

use crate::collections::list::list::ListTokens;
use crate::shared::rows::RowKey;
use crate::shared::{self, drag_label::drag_label};
use crate::strings;

/// One item's widget, built from its key when it is first shown, and kept while an item with that key is there, wherever it moves.
type ItemBuilder<K> = Rc<dyn Fn(K) -> Result<Box<dyn LayoutItem>, LayoutError>>;

/// An item's place: which container, and where in it. As a drop place, `index` counts slots in that container before the move, the frame [`telar::apply_move`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ZonePlace {
    /// Which container: the `zone` number its [`reorder_zone`] was given.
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

/// Where a container's items stand.
enum Extent {
    /// Every item is built, and stands where layout put its box.
    Built(Boxes),
    /// Only the items the scroll shows are built, and every item stands where `rows` places it, across the box `list` the rows are laid out in.
    Rows {
        rows: VirtualRows,
        list: ReadSignal<Rect>,
    },
}

/// What a container lays out: its items, and the room the item in hand stands in.
#[derive(Clone, PartialEq, Eq)]
enum Laid<K> {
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
    extent: Extent,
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
        let items = match &self.extent {
            Extent::Built(boxes) => {
                let boxes = boxes.borrow();
                (self.keys)()
                    .iter()
                    .take(len)
                    .map(|key| boxes.get(key).map(|rect| rect.peek()).unwrap_or_default())
                    .collect()
            }
            Extent::Rows { rows, list, .. } => {
                let list = list.get();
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
type OnDrop<P> = Handler<fn(P, DropPlace<ZonePlace>)>;
type OnDetach<P> = Handler<fn(P, (f32, f32))>;
type Label = Rc<dyn Fn(ZonePlace) -> String>;
type OnActivate = Handler<fn(ZonePlace)>;

/// What a group asks and tells its caller.
struct Reports<P> {
    accepts: Option<Accepts<P>>,
    on_drop: Option<OnDrop<P>>,
    on_detach: Option<OnDetach<P>>,
    label: Option<Label>,
    on_activate: Option<OnActivate>,
}

impl<P> Default for Reports<P> {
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

/// A set of containers, each a [`reorder_zone`] naming the group, whose items are dragged within and between them, and to and from the other areas of the same [`DragSession`].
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
        self.0.reports.borrow_mut().on_drop = Some(Handler::from(on_drop));
        self
    }

    /// Lets an item dropped over no area that accepts it leave the group, told where it was dropped in surface coordinates.
    pub fn on_detach(self, on_detach: impl Fn(P, (f32, f32)) + 'static) -> Self {
        self.0.reports.borrow_mut().on_detach = Some(Handler::from(on_detach));
        self
    }

    /// What an item is called, shown beside the pointer while it is carried: what keeps a payload readable once it has left the container that clips its item.
    pub fn label(self, label: impl Fn(ZonePlace) -> String + 'static) -> Self {
        self.0.reports.borrow_mut().label = Some(Rc::new(label));
        self
    }

    /// Told which item a click or Enter opened: a press that never traveled past the drag threshold, or Enter on the focused item. Without it the group takes neither, and Enter stays with whatever is around it.
    pub fn on_activate(self, on_activate: impl Fn(ZonePlace) + 'static) -> Self {
        self.0.reports.borrow_mut().on_activate = Some(Handler::from(on_activate));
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

    /// Container `index`, holding an item for each of `items`, built by `item` the first time its key is there.
    fn built_zone<K: RowKey>(
        &self,
        index: usize,
        Listed { items, item, .. }: Listed<K>,
        shape: Shape,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let Shape {
            label,
            orientation: axis,
            gap,
            wrap_items,
            min_extent,
        } = shape;
        let count = counted(&items);
        let boxes: Boxes = Rc::new(RefCell::new(HashMap::new()));
        let build = {
            let group = Rc::clone(&self.0);
            let boxes = Rc::clone(&boxes);
            let items = items.clone();
            let count = count.clone();
            move |laid: Laid<K>| {
                let Laid::Item(key) = laid else {
                    return group.room_box();
                };
                let hash = hashed(&key);
                let built = group.item(
                    placed(index, &items, key.clone()),
                    ItemLayout {
                        axis,
                        wrap: wrap_items,
                        count: count.clone(),
                        counted: false,
                    },
                    item(key)?,
                )?;
                let rect = layout_signal(built.layout_node()).ok_or_else(|| {
                    LayoutError::Engine(
                        "reorder zone: an item's layout node is not in the live tree".into(),
                    )
                })?;
                boxes.borrow_mut().insert(hash, rect);
                let forget = Rc::downgrade(&boxes);
                on_cleanup(move || {
                    if let Some(boxes) = forget.upgrade() {
                        boxes.borrow_mut().remove(&hash);
                    }
                });
                Ok(built)
            }
        };
        let source = {
            let group = Rc::clone(&self.0);
            let items = items.clone();
            move || group.laid_out(index, items.get())
        };
        let style = LayoutStyle::new().flex_axis(axis).gap(gap);
        let style = match wrap_items {
            true => style.flex_wrap(),
            false => style,
        };
        let list = ReactiveList::with_style(style, source, |laid: &Laid<K>| laid.clone(), build)?;
        self.container(
            index,
            box_item(list),
            Extent::Built(boxes),
            Lane {
                keys: hashes(&items),
                label,
                count,
                axis,
                gap,
                min_extent,
            },
        )
    }

    /// Container `index` running down a scroll, holding one item for each of `items` and building only those `rows` places in view and `overscan` px past each edge.
    fn windowed_zone<K: RowKey>(
        &self,
        index: usize,
        Listed { items, item, .. }: Listed<K>,
        (rows, overscan): (VirtualRows, f32),
        Shape {
            label, min_extent, ..
        }: Shape,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let count = counted(&items);
        let keys = hashes(&items);
        let build = {
            let group = Rc::clone(&self.0);
            let count = count.clone();
            let items = items.clone();
            move |_: usize, laid: Laid<K>| {
                let Laid::Item(key) = laid else {
                    return group.room_box();
                };
                let child = item(key.clone())?;
                group.item(
                    placed(index, &items, key),
                    ItemLayout {
                        axis: Axis::Vertical,
                        wrap: false,
                        count: count.clone(),
                        counted: true,
                    },
                    child,
                )
            }
        };
        let source = {
            let group = Rc::clone(&self.0);
            let items = items.clone();
            move || group.laid_out(index, items.get())
        };
        let list = VirtualList::measured(
            LayoutStyle::column(),
            rows.clone(),
            overscan,
            source,
            |laid: &Laid<K>| laid.clone(),
            build,
        )?;
        let list_rect = layout_signal(list.layout_node()).ok_or_else(|| {
            LayoutError::Engine("reorder zone: its list is not in the live tree".into())
        })?;
        self.container(
            index,
            box_item(list),
            Extent::Rows {
                rows,
                list: list_rect,
            },
            Lane {
                keys,
                label,
                count,
                axis: Axis::Vertical,
                gap: 0.0,
                min_extent,
            },
        )
    }

    /// Container `index` around `list`, its items standing as `extent` says, registered with the group and as an area of the session.
    fn container(
        &self,
        index: usize,
        list: Box<dyn LayoutItem>,
        extent: Extent,
        lane: Lane,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let Lane {
            keys,
            label,
            count,
            axis,
            gap,
            min_extent,
        } = lane;
        let said = signal(Announcement::default());
        let mut container = Container::new(
            LayoutStyle::column()
                .min_width(min_extent)
                .min_height(min_extent),
            vec![list, insertion_line(&self.0, index, gap)?],
        )?
        .role(Role::List);
        if let Some(label) = label {
            container = container.a11y_label(move || label.get());
        }
        let node = container.layout_node();
        let rect = layout_signal(node).ok_or_else(|| {
            LayoutError::Engine("reorder zone: its layout node is not in the live tree".into())
        })?;
        let zone = Rc::new(Zone {
            area: Cell::new(None),
            node,
            rect,
            extent,
            keys,
            count,
            axis,
            said,
        });
        self.0.register(index, Rc::clone(&zone));
        let area = self.0.session.area(self.0.area(node, index, axis));
        zone.area.set(Some(area));
        let over_the_list = LayoutStyle::new()
            .absolute()
            .inset_top(0.0)
            .inset_bottom(0.0)
            .inset_start(0.0)
            .inset_end(0.0);
        let status = Container::new(over_the_list, Vec::new())?
            .input_transparent()
            .role(Role::Status)
            .announces(move || said.get());
        Ok(box_item(Container::new(
            LayoutStyle::column(),
            vec![box_item(container), box_item(status)],
        )?))
    }
}

/// How a container runs: the keys of its items and how many there are, what a reader calls it, along which axis they run, how far apart, and the least it measures on both axes.
struct Lane {
    keys: Rc<dyn Fn() -> Vec<u64>>,
    label: Option<Reactive<String>>,
    count: Reactive<usize>,
    axis: Axis,
    gap: f32,
    min_extent: f32,
}

/// What an item needs to know of the container it sits in.
struct ItemLayout {
    axis: Axis,
    /// Whether the container's items wrap onto further lines, which an item kept to its own container is carried across.
    wrap: bool,
    count: Reactive<usize>,
    /// Whether the item says where it stands among them all, as an item of a container that builds only some of them has to: a reader cannot count the items that are not built.
    counted: bool,
}

/// Where an item stands now, read through the keys of its container, so an item kept across a move knows its new place.
type Place = Rc<dyn Fn() -> ZonePlace>;

/// The place of the item named `key` in container `zone`, whose items are `items`.
fn placed<K: RowKey>(zone: usize, items: &Reactive<Vec<K>>, key: K) -> Place {
    let items = items.clone();
    Rc::new(move || {
        let at = items.get().iter().position(|item| *item == key);
        ZonePlace::new(zone, at.unwrap_or_default())
    })
}

fn counted<K: RowKey>(items: &Reactive<Vec<K>>) -> Reactive<usize> {
    let items = items.clone();
    Reactive::of(move || items.get().len())
}

fn hashes<K: RowKey>(items: &Reactive<Vec<K>>) -> Rc<dyn Fn() -> Vec<u64>> {
    let items = items.clone();
    Rc::new(move || untrack(|| items.get()).iter().map(hashed).collect())
}

/// The box an item of `size` stands in: padded and at least as tall as a list's row, what it holds centered across it.
fn item_box(size: ControlSize) -> LayoutStyle {
    let tokens = ListTokens::current();
    LayoutStyle::row()
        .align_items(AlignItems::CENTER)
        .min_height(tokens.row_height(size))
        .padding_horizontal(tokens.pad_x(size))
}

/// The place of the item at `index` among `count`.
fn position_in(index: usize, count: usize) -> SetPosition {
    let count = count.max(index + 1);
    SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN.saturating_add(u32::try_from(index).unwrap_or(u32::MAX - 1)),
        size: NonZeroU32::new(u32::try_from(count).unwrap_or(u32::MAX)).unwrap_or(NonZeroU32::MAX),
    }
}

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

    /// Wraps `child`, the item standing where `place` says, in what makes it an item of the group: the drop highlight, the label beside the pointer, the step, the activation and the pick-up.
    fn item(
        self: &Rc<Self>,
        place: Place,
        layout: ItemLayout,
        child: Box<dyn LayoutItem>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let ItemLayout {
            axis,
            wrap,
            count,
            counted,
        } = layout;
        let label = self.reports.borrow().label.clone();
        let mut children = vec![child];
        if label.is_some() {
            let group = Rc::clone(self);
            let place = Rc::clone(&place);
            children.push(drag_label(&self.session, move || {
                group.carried() == Some(place())
            })?);
        }
        let size = self.size.get();
        let paint = |group: Rc<Self>, place: Place, wash: Option<Color>| {
            move |_: Rect| {
                let style = RectStyle::default()
                    .with_radius(BorderRadius::all(ListTokens::current().radius()));
                match group.target() == Some(DropPlace::Inside(place())) {
                    true => style
                        .with_fill(shared::held_wash())
                        .with_border(Border::uniform(
                            shared::accent(),
                            shared::border_width_strong(),
                        )),
                    false => match wash {
                        Some(wash) => style.with_fill(wash),
                        None => style,
                    },
                }
            }
        };
        let mut wrapper = StyledContainer::new(
            item_box(size),
            paint(Rc::clone(self), Rc::clone(&place), None),
            children,
        )?
        .hover_style(paint(
            Rc::clone(self),
            Rc::clone(&place),
            Some(shared::hover_wash()),
        ));
        if self.drop_preview.get() == DropPreview::Gap {
            let group = Rc::clone(self);
            let place = Rc::clone(&place);
            // Read only inside the restyle effect: `item` runs inside the list's reconcile effect, and a read here would reconcile the list from inside its own event dispatch.
            wrapper = wrapper.styled_by(move || match group.lifted() == Some(place()) {
                true => group.out_of_flow(item_box(size)),
                false => item_box(size),
            });
        }
        let mut kept = Step::chords(axis);
        if let Some(on_activate) = self.reports.borrow().on_activate.clone() {
            let place = Rc::clone(&place);
            wrapper = wrapper.on_press(move |_| on_activate.run(place()));
            kept = kept | ConsumedKeys::ENTER;
        }
        wrapper = wrapper.consumes_keys(move || kept);
        let wrapper = wrapper
            .transform({
                let group = Rc::clone(self);
                let place = Rc::clone(&place);
                move |laid| {
                    let slot = place();
                    if group.lifted() != Some(slot) {
                        return None;
                    }
                    let (dx, dy) = group.session.travel()?;
                    let was = group.measured_item(slot).unwrap_or(laid);
                    Some(Transform::translate(
                        was.x + dx - laid.x,
                        was.y + dy - laid.y,
                    ))
                }
            })
            .stop(Role::ListItem);
        let held = wrapper.layout_node();
        let wrapper = wrapper.on_key({
            let group = Rc::clone(self);
            let place = Rc::clone(&place);
            move |key: &Key| -> bool { group.step_key(place(), axis, use_direction_at(held), key) }
        });
        if counted && let Some(id) = wrapper.focus_id() {
            let place = Rc::clone(&place);
            let count = count.clone();
            effect(move || focus::set_position(id, position_in(place().index, count.get())));
        }
        let node = wrapper.layout_node();
        self.items
            .borrow_mut()
            .push((node, Rc::clone(&place), wrapper.focus_id()));
        let group = Rc::downgrade(self);
        on_cleanup(move || {
            if let Some(group) = group.upgrade() {
                group.items.borrow_mut().retain(|(at, _, _)| *at != node);
            }
        });
        let mut picked = DragItem::new({
            let group = Rc::clone(self);
            let place = Rc::clone(&place);
            move || {
                let slot = place();
                let payload = (group.payload)(slot)?;
                group.freeze();
                group.picked.set(Some((node, slot)));
                Some(payload)
            }
        })
        .threshold(self.threshold.get());
        if let Some(label) = label {
            let place = Rc::clone(&place);
            picked = picked.label(move || label(place()));
        }
        if let Some(on_detach) = self.reports.borrow().on_detach.clone() {
            picked = picked.on_detach(move |payload, at| on_detach.run(payload, at));
        }
        if self.reach.get() == DropReach::OwnZone {
            let group = Rc::clone(self);
            picked = picked.within(move || group.bounds(place()));
            if !wrap {
                picked = picked.along(axis);
            }
        }
        Ok(box_item(self.session.item(wrapper, picked)))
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
        let rows = self.zone(slot.zone).and_then(|zone| match &zone.extent {
            Extent::Rows { rows, .. } => Some(rows.clone()),
            Extent::Built(_) => None,
        });
        if let Some(rows) = rows {
            rows.reveal(slot.index, 0.0);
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

    /// What container `zone` lays out: its `items`, and the room for the item in hand when it stands there.
    fn laid_out<K>(&self, zone: usize, items: Vec<K>) -> Vec<Laid<K>> {
        let mut laid: Vec<Laid<K>> = items.into_iter().map(Laid::Item).collect();
        if let Some(room) = self.room().filter(|room| room.zone == zone) {
            laid.insert(room.index.min(laid.len()), Laid::Room);
        }
        laid
    }

    /// The size of the item in hand as it stood when it was picked up.
    fn lifted_size(&self) -> (f32, f32) {
        untrack(|| self.lifted().and_then(|from| self.measured_item(from)))
            .map_or((0.0, 0.0), |rect| (rect.width, rect.height))
    }

    /// `base` taken out of its container's flow at the size it stood at, so the container closes over the item lifted out of it.
    fn out_of_flow(&self, base: LayoutStyle) -> LayoutStyle {
        let (width, height) = self.lifted_size();
        base.absolute().width(width).height(height)
    }

    /// The room the item lifted out of the containers would land in: an empty box of its size, laid out among the items as the item would be.
    fn room_box(&self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let (width, height) = self.lifted_size();
        Ok(box_item(Container::new(
            LayoutStyle::new().width(width).height(height),
            Vec::new(),
        )?))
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

/// The rule drawn across container `zone` at the gap a payload would land in: for a payload from elsewhere, and for one of the group's own under [`DropPreview::Line`].
fn insertion_line<P: Clone + 'static>(
    group: &Rc<Group<P>>,
    zone: usize,
    gap: f32,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let rule: Rc<dyn Fn() -> Option<Rect>> = {
        let group = Rc::clone(group);
        Rc::new(move || {
            if group.lifted().is_some() {
                return None;
            }
            match group.target()? {
                DropPlace::Between(to) if to.zone == zone => {
                    Some(rule_at(&group.measured(zone)?, to.index, gap))
                }
                _ => None,
            }
        })
    };
    let line_box = {
        let rule = Rc::clone(&rule);
        move || {
            let (width, height) = rule().map_or((0.0, 0.0), |rule| (rule.width, rule.height));
            LayoutStyle::new()
                .absolute()
                .inset_top(0.0)
                .inset_start(0.0)
                .width(width)
                .height(height)
        }
    };
    let line = StyledContainer::new(
        line_box(),
        {
            let rule = Rc::clone(&rule);
            move |_| match rule() {
                Some(_) => RectStyle::default().with_fill(shared::accent()),
                None => RectStyle::default(),
            }
        },
        vec![],
    )?
    .styled_by(line_box)
    .input_transparent()
    .transform(move |rect| {
        let rule = rule()?;
        Some(Transform::translate(rule.x - rect.x, rule.y - rect.y))
    });
    Ok(box_item(line))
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

/// One container of a [`ReorderGroup`].
#[derive(Props)]
pub struct ReorderZoneProps<P: Clone + 'static, K: RowKey> {
    /// The group the container belongs to, whose items are dragged within and between its containers.
    pub group: ReorderGroup<P>,
    /// This container's number in the group. The keyboard steps through containers in this order.
    #[props(default)]
    pub zone: usize,
    /// The items, written in a `for … key` loop: one per element of what the loop reads, built the first time its key is there and kept under it while it moves. A `virtual` loop, inside a `scroll`, builds only the items its scroll shows, and is then all the container holds.
    #[props(default)]
    pub children: ReorderItems<K>,
    /// What a reader calls the container. `None` (the default) leaves it to whatever is drawn beside it, such as a column's heading.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// The way the items run: one under the other (`vertical`, the default), as they always do around a `virtual` loop, whose rows run down its scroll, or side by side from the inline start (`horizontal`).
    #[props(default = Axis::Vertical)]
    pub orientation: Axis,
    /// The space between two items. A container of a `virtual` loop stacks its items as they come, so the space between them belongs inside what each row builds.
    #[props(default)]
    pub gap: f32,
    /// Whether the items run on into further lines once they reach the end of the container, `gap` apart both ways, rather than staying on one: a row of chips that wraps. An item is carried across the lines, and a drop lands on the line the pointer is on. A `virtual` loop keeps to one line.
    #[props(default)]
    pub wrap_items: bool,
    /// The smallest the container gets on both axes, so an empty one is still somewhere to drop.
    #[props(default = shared::MIN_TARGET)]
    pub min_extent: f32,
}

/// One container of `group`, whose items are the rows of the loop its markup writes.
///
/// The container is announced as a list under its `label`, each item as a list item that takes focus and says where it stands. Written around a `virtual` loop inside a `scroll`, it builds only the items the scroll shows: every item is still a drop target and a stop for the keyboard's step, the unbuilt ones standing where the scroll places them, an item in hand stays in hand when it scrolls out of the built window, and Alt+↑ or Alt+↓ steps the focused item past the edge of the view, which follows it.
pub fn reorder_zone<P: Clone + 'static, K: RowKey>(
    props: ReorderZoneProps<P, K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ReorderZoneProps {
        group,
        zone,
        children,
        label,
        orientation,
        gap,
        wrap_items,
        min_extent,
    } = props;
    let listed = children.listed()?;
    let shape = Shape {
        label,
        orientation,
        gap,
        wrap_items,
        min_extent,
    };
    match listed.window.clone() {
        None => group.built_zone(zone, listed, shape),
        Some(_) if orientation == Axis::Horizontal => Err(LayoutError::Engine(
            "reorder zone: a `virtual` loop runs down its scroll, so its container is `vertical`"
                .into(),
        )),
        Some(_) if wrap_items => Err(LayoutError::Engine(
            "reorder zone: a `virtual` loop runs down its scroll on one line, so its container does not take `wrap_items`"
                .into(),
        )),
        Some(RowWindow::Fixed {
            viewport,
            row_height,
        }) => group.windowed_zone(
            zone,
            listed,
            (VirtualRows::new(viewport, row_height), row_height * 2.0),
            shape,
        ),
        Some(RowWindow::Measured { rows, overscan }) => {
            group.windowed_zone(zone, listed, (rows, overscan), shape)
        }
    }
}

/// How a container is drawn and named.
struct Shape {
    label: Option<Reactive<String>>,
    orientation: Axis,
    gap: f32,
    wrap_items: bool,
    min_extent: f32,
}

/// What builds one item, once: `None` once it has.
type Build = Rc<dyn Fn() -> Option<Result<Box<dyn LayoutItem>, LayoutError>>>;

/// One loop's items as it reads them now: each key with what builds its item.
type Listing<K> = Rc<dyn Fn() -> Vec<(K, Build)>>;

type Recipe<K> = dyn Fn(&mut ReorderSink<K>) -> Result<(), LayoutError>;

/// The items of a [`reorder_zone`] or a [`reorderable`](crate::reorderable), keyed by `K`, as its markup declares them: the rows of its `for … key` loops, each built only once its key is there and kept under it while it moves.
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

/// A container's items as its loops read them: their keys, followed reactively, what builds the item of a key, and how a `virtual` loop windows them.
struct Listed<K> {
    items: Reactive<Vec<K>>,
    item: ItemBuilder<K>,
    window: Option<RowWindow>,
}

impl<K: RowKey> ReorderItems<K> {
    /// The keys of the items as their loops read them, and what builds the item of a key from what its loop last read, reading the loops again for an item built before, as one a scroll dropped and shows again.
    fn listed(&self) -> Result<Listed<K>, LayoutError> {
        let mut sink = ReorderSink {
            loops: Vec::new(),
            window: None,
        };
        if let Some(recipe) = &self.0 {
            recipe(&mut sink)?;
        }
        let ReorderSink { loops, window } = sink;
        let loops: Rc<[Listing<K>]> = loops.into();
        let builds: Rc<RefCell<HashMap<K, Build>>> = Rc::default();
        let list = {
            let loops = Rc::clone(&loops);
            let builds = Rc::clone(&builds);
            move || {
                let listed: Vec<(K, Build)> = loops.iter().flat_map(|listing| listing()).collect();
                let keys = listed.iter().map(|(key, _)| key.clone()).collect();
                *builds.borrow_mut() = listed.into_iter().collect();
                keys
            }
        };
        let keys = {
            let list = list.clone();
            memo(list)
        };
        let item: ItemBuilder<K> = Rc::new(move |key: K| {
            let build = || builds.borrow().get(&key).cloned().and_then(|build| build());
            if let Some(built) = build() {
                return built;
            }
            untrack(&list);
            build().unwrap_or_else(|| {
                Err(LayoutError::Engine(
                    "reorder zone: an item's key is no longer listed".into(),
                ))
            })
        });
        Ok(Listed {
            items: Reactive::of(move || keys.get()),
            item,
            window,
        })
    }
}

/// What the markup of a [`reorder_zone`] or a [`reorderable`](crate::reorderable) declares its items into: the loops that write them. It leaves out [`MarkupVirtualBeside`](telar::__markup::MarkupVirtualBeside), so a `virtual` loop is the only thing it holds.
pub struct ReorderSink<K: 'static> {
    loops: Vec<Listing<K>>,
    window: Option<RowWindow>,
}

impl<K: RowKey> ReorderSink<K> {
    fn list<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, T) -> Result<(), LayoutError> + 'static,
    ) {
        let row = Rc::new(row);
        self.loops.push(Rc::new(move || {
            source()
                .into_iter()
                .map(|value| {
                    let named = key(&value);
                    let row = Rc::clone(&row);
                    let value = RefCell::new(Some(value));
                    let build: Build = Rc::new(move || {
                        let value = value.borrow_mut().take()?;
                        Some(ChildrenSink::row_item(|sink| row(sink, value)))
                    });
                    (named, build)
                })
                .collect()
        }));
    }
}

impl<K: RowKey> MarkupEach<K> for ReorderSink<K> {
    type Row = ChildrenSink;

    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, T) -> Result<(), LayoutError> + 'static,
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
        window: RowWindow,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.window = Some(window);
        self.list(source, key, row);
        Ok(())
    }
}

/// What the markup of a [`reorder_zone`] or a [`reorderable`](crate::reorderable) may write outside a loop: nothing, since an item is kept under its key while it moves.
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
