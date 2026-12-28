//! A scroll that comes to rest at snap points: where they are, which one the view rests at, and how it gets there.
//!
//! Every place is counted along the scroll's travel from its start toward its end, so the choices read the same in either direction: right to left the start is the highest offset across, and a place a reader sees first is still the first place.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use geometry_core::{Align, Insets, Rect};
use i18n_core::Direction;
use layout_core::NodeId;
use reactive_core::{AtDisposal, Pace, Paced, ReadSignal, RwSignal};
use renderer_core::{ScrollMotion, ScrollTo};
use theme_core::use_theme_tokens;

use crate::Axis;
use crate::fling::{Settle, coast};
use crate::scroll_area::{Commanded, Travel, command_offset, travels};
use crate::snap::{Landing, SAME_PLACE, Snap, SnapFling, SnapRest, nearest, snap_landing};

/// How long a wheel or a touchpad that reports no end of its gesture has to rest before the view comes to rest at a point: a pause this long is a stop, as it is to a fling's speed.
const WHEEL_REST: Duration = Duration::from_millis(100);

/// One place the view comes to rest at, counted along the travel from its start. An item longer than the view lets it rest anywhere from showing the item's start to showing its end, from `from` to `to`; any other is the one place `at`.
#[derive(Clone, PartialEq, Debug)]
struct Place {
    at: f32,
    from: f32,
    to: f32,
    /// The items that come to rest here.
    items: Vec<NodeId>,
}

impl Place {
    fn spans(&self) -> bool {
        self.to > self.from
    }

    fn holds(&self, along: f32) -> bool {
        self.spans() && along >= self.from - SAME_PLACE && along <= self.to + SAME_PLACE
    }
}

/// The places along one scroll's travel, as last laid out.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Points {
    travel: Travel,
    /// How long the part of the view the arrival margin leaves is along the axis.
    port: f32,
    places: Vec<Place>,
    /// The viewport and the content they were worked out against: read against any other, they are out of date.
    laid_out: (Rect, Rect),
}

impl Points {
    /// The places a view `viewport` onto `content` read in `direction`, `margin` short of its edges, comes to rest at as `snap` says, one for each of `items`, laid out at its rect in the content's space; items that come to rest at the same place are one.
    pub(crate) fn work_out(
        snap: Snap,
        viewport: Rect,
        content: Rect,
        items: &[(NodeId, Rect)],
        margin: Insets,
        direction: Direction,
    ) -> Self {
        let (across, down) = travels(viewport, content, direction);
        let (travel, view, before, after, from_far) = match snap.axis {
            Axis::Horizontal => (
                across,
                viewport.width,
                margin.left,
                margin.right,
                direction.is_rtl(),
            ),
            Axis::Vertical => (down, viewport.height, margin.top, margin.bottom, false),
        };
        let port = (view - before - after).max(0.0);
        let along = |offset: f32| travel.along(offset).clamp(0.0, travel.length());
        let mut places: Vec<Place> = items
            .iter()
            .map(|&(node, item)| {
                let (low, size) = match snap.axis {
                    Axis::Horizontal => (item.x, item.width),
                    Axis::Vertical => (item.y, item.height),
                };
                let low_edge = low - before;
                let high_edge = low + size - (view - after);
                let (start, end) = match from_far {
                    true => (high_edge, low_edge),
                    false => (low_edge, high_edge),
                };
                let at = along(match snap.align {
                    Align::Start => start,
                    Align::End => end,
                    Align::Center => low + size / 2.0 - (before + port / 2.0),
                });
                let (from, to) = match size > port + SAME_PLACE {
                    true => (along(start), along(end)),
                    false => (at, at),
                };
                Place {
                    at,
                    from,
                    to,
                    items: vec![node],
                }
            })
            .collect();
        places.sort_by(|a, b| a.at.total_cmp(&b.at));
        places.dedup_by(|later, kept| {
            let same = later.at - kept.at < SAME_PLACE;
            if same {
                kept.from = kept.from.min(later.from);
                kept.to = kept.to.max(later.to);
                kept.items.append(&mut later.items);
            }
            same
        });
        Self {
            travel,
            port,
            places,
            laid_out: (viewport, content),
        }
    }

    fn len(&self) -> usize {
        self.places.len()
    }

    fn ats(&self) -> Vec<f32> {
        self.places.iter().map(|place| place.at).collect()
    }

    fn along(&self, offset: f32) -> f32 {
        self.travel.along(offset)
    }

    fn offset(&self, along: f32) -> f32 {
        self.travel.at_along(along)
    }

    fn offset_of(&self, index: usize) -> f32 {
        self.offset(self.places[index].at)
    }

    fn holding(&self, along: f32) -> Option<usize> {
        self.places.iter().position(|place| place.holds(along))
    }

    /// The place a view at `along` is at: inside an item longer than the view, or nearest.
    fn nearest(&self, along: f32) -> Option<usize> {
        self.holding(along).or_else(|| nearest(&self.ats(), along))
    }

    fn at_place(&self, along: f32) -> bool {
        self.places
            .iter()
            .any(|place| (place.at - along).abs() < SAME_PLACE)
    }

    /// Whether `index` is near enough `along` to come to rest at under [`SnapRest::Near`]: within a third of the view.
    fn near(&self, index: usize, along: f32) -> bool {
        (self.places[index].at - along).abs() <= self.port / 3.0
    }

    /// The place a view let go of at `along`, moving `velocity` px a second toward the end, comes to rest at; `None` where it comes to rest where its own motion stops it.
    fn landing(&self, snap: Snap, along: f32, velocity: f32) -> Option<usize> {
        let free = (along + coast(velocity)).clamp(0.0, self.travel.length());
        if self.holding(free).is_some() {
            return None;
        }
        let ats = self.ats();
        let last = ats.len().checked_sub(1)?;
        let index = match (snap.fling, snap_landing(&ats, along, velocity)?) {
            (_, Landing::Thrown(None)) => match velocity > 0.0 {
                true => last,
                false => 0,
            },
            (SnapFling::One, Landing::Thrown(Some(index)) | Landing::Dropped(index)) => index,
            (SnapFling::Several, Landing::Thrown(Some(next))) => {
                let carried = nearest(&ats, free)?;
                match velocity > 0.0 {
                    true => carried.max(next),
                    false => carried.min(next),
                }
            }
            (SnapFling::Several, Landing::Dropped(_)) => nearest(&ats, free)?,
        };
        match snap.rest {
            SnapRest::Near if !self.near(index, free) => None,
            _ => Some(index),
        }
    }

    /// Where a move asked from `along` to `to` comes to rest: at the place beyond `along` that way nearest `to`, or at `to` itself inside an item longer than the view, or past every place under [`SnapRest::Near`].
    fn toward(&self, snap: Snap, along: f32, to: f32) -> f32 {
        let to = to.clamp(0.0, self.travel.length());
        if self.holding(to).is_some() {
            return to;
        }
        let way = to - along;
        let beyond = self
            .places
            .iter()
            .enumerate()
            .filter(|(_, place)| (place.at - along) * way.signum() > SAME_PLACE)
            .min_by(|a, b| (a.1.at - to).abs().total_cmp(&(b.1.at - to).abs()))
            .map(|(index, _)| index);
        match (beyond, snap.rest) {
            (Some(index), SnapRest::Near) if !self.near(index, to) => to,
            (Some(index), _) => self.places[index].at,
            (None, SnapRest::Near) => to,
            (None, SnapRest::Always) => along,
        }
    }
}

/// One scroll area's snapping: shared by the area, which moves the view at the end of a gesture, and every [`ScrollViewport`](crate::ScrollViewport) handed out for it, which reads the place it rests at and asks for one.
pub(crate) struct ScrollSnap {
    snap: Cell<Option<Snap>>,
    area: NodeId,
    offsets: (RwSignal<f32>, RwSignal<f32>),
    commanded: Commanded,
    viewport: ReadSignal<Rect>,
    /// All that the area scrolls, the content and the padding around it.
    extent: Cell<Option<ReadSignal<Rect>>>,
    arrival: RwSignal<Insets>,
    points: RefCell<Option<Points>>,
    items: RwSignal<Vec<NodeId>>,
    /// How many of the content's items each point stands for, the first of each run of them. See [`LayoutScrollArea::snap_every`](crate::LayoutScrollArea::snap_every).
    pub(crate) every: RwSignal<std::num::NonZeroUsize>,
    index: RwSignal<usize>,
    count: RwSignal<usize>,
    /// Whether the view stands at the place [`index`](Self::index) names, which a change of layout keeps it at.
    at_point: Cell<bool>,
    /// A place asked for before the places were known.
    asked: Cell<Option<usize>>,
    settle: RefCell<Option<Rc<Settle>>>,
    /// Where a surface that holds the content was asked to glide the view along the axis, until it reports the view there: on its way, as a settle is.
    gliding: Cell<Option<f32>>,
    /// Whether a mouse dragging the content holds it, or the view is on its way to where that drag let it go: a surface that holds the content lets go of its own snapping meanwhile, which would pull the content away from under the pointer.
    dragged: RwSignal<bool>,
    /// Whether a hand holds the content, a finger on the screen: until it lets go, where the view stands is the hand's.
    held: Cell<bool>,
    resting: Paced<()>,
}

impl ScrollSnap {
    pub(crate) fn new(
        area: NodeId,
        offsets: (RwSignal<f32>, RwSignal<f32>),
        commanded: Commanded,
        viewport: ReadSignal<Rect>,
        arrival: RwSignal<Insets>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            snap: Cell::new(None),
            area,
            offsets,
            commanded,
            viewport,
            extent: Cell::new(None),
            arrival,
            points: RefCell::new(None),
            items: reactive_core::signal(Vec::new()),
            every: reactive_core::signal(std::num::NonZeroUsize::MIN),
            index: reactive_core::signal(0),
            count: reactive_core::signal(0),
            at_point: Cell::new(false),
            asked: Cell::new(None),
            settle: RefCell::new(None),
            gliding: Cell::new(None),
            dragged: reactive_core::signal(false),
            held: Cell::new(false),
            resting: Pace::debounce(WHEEL_REST).run(AtDisposal::Cancel, {
                let this = Weak::clone(this);
                move |()| {
                    if let Some(this) = this.upgrade()
                        && !this.held.get()
                        && !this.settling()
                    {
                        this.rest_after(0.0);
                    }
                }
            }),
        })
    }

    pub(crate) fn hold_extent(&self, extent: ReadSignal<Rect>) {
        self.extent.set(Some(extent));
    }

    pub(crate) fn declare(&self, snap: Snap) {
        self.snap.set(Some(snap));
    }

    pub(crate) fn snap(&self) -> Option<Snap> {
        self.snap.get()
    }

    /// The axis this area moves to its points itself at the end of a gesture: none on a surface that holds the content, whose own scrolling comes to rest there.
    pub(crate) fn gestures_on(&self) -> Option<Axis> {
        self.snap
            .get()
            .filter(|_| !crate::conventions::scrolls_content())
            .map(|snap| snap.axis)
    }

    fn offset(&self, axis: Axis) -> RwSignal<f32> {
        match axis {
            Axis::Horizontal => self.offsets.0,
            Axis::Vertical => self.offsets.1,
        }
    }

    /// The place the view rests at, read reactively.
    pub(crate) fn index(&self) -> usize {
        self.index.get()
    }

    pub(crate) fn index_signal(&self) -> RwSignal<usize> {
        self.index
    }

    /// How many places there are, read reactively.
    pub(crate) fn count(&self) -> usize {
        self.count.get()
    }

    /// Where the view comes to rest, as a document is told, read reactively: `None` where it rests anywhere, and while a mouse drags the content or the view is on its way to where that drag let it go, since the document's own snapping would pull it elsewhere.
    pub(crate) fn described(&self) -> Option<renderer_core::ScrollSnap> {
        let snap = self.snap.get()?;
        if self.dragged.get() {
            return None;
        }
        Some(renderer_core::ScrollSnap {
            axis: snap.axis,
            align: snap.align,
            always: snap.rest == SnapRest::Always,
            one_at_a_time: snap.fling == SnapFling::One,
            items: self
                .items
                .get()
                .into_iter()
                .map(|node| renderer_core::ElementId(node.into()))
                .collect(),
        })
    }

    /// The direction the area is read in, the margin short of its edges and its view and content as laid out, read reactively: what the places are worked out from. `None` before both are laid out.
    pub(crate) fn layout(&self) -> Option<(Snap, Rect, Rect, Insets, Direction)> {
        let snap = self.snap.get()?;
        let viewport = self.viewport.get();
        let content = self.extent.get()?.get();
        if viewport.height <= 0.0 || content.height <= 0.0 {
            return None;
        }
        Some((
            snap,
            viewport,
            content,
            self.arrival.get(),
            crate::inherit::use_direction_at(self.area),
        ))
    }

    /// Runs `f` with the places, unless the layout has moved since they were worked out.
    fn with_points<R>(&self, f: impl FnOnce(&Points) -> R) -> Option<R> {
        let points = self.points.borrow();
        let points = points.as_ref()?;
        let content = self.extent.get()?.peek();
        (points.laid_out == (self.viewport.peek(), content) && points.len() > 0).then(|| f(points))
    }

    fn settling(&self) -> bool {
        self.gliding.get().is_some()
            || self
                .settle
                .borrow()
                .as_ref()
                .is_some_and(|settle| settle.moving())
    }

    fn stop_settle(&self) {
        self.gliding.set(None);
        if let Some(settle) = self.settle.borrow_mut().take() {
            settle.stop();
        }
    }

    /// A hand has taken hold of the content: whatever was settling stops where it stands, and until it lets go the view is the hand's.
    pub(crate) fn hold(&self) {
        self.held.set(true);
        self.stop_settle();
        self.resting.cancel();
    }

    /// Stops a settle under way, for a gesture now in charge of the offset.
    pub(crate) fn interrupt(&self) {
        self.stop_settle();
    }

    /// The hand has let go; [`rest_after`](Self::rest_after) says where the view goes.
    pub(crate) fn let_go(&self) {
        self.held.set(false);
    }

    /// Says a mouse drags the content, or, once it lets go, that nothing holds the view any more but a glide it was let go into. See [`dragged`](Self::dragged).
    pub(crate) fn drag(&self, dragged: bool) {
        self.dragged.set_if_changed(dragged);
    }

    /// Lets go of a glide a surface that holds the content was asked for, for a scroll of the surface's own or a jump that took over from it: where the surface stops is where the view is.
    pub(crate) fn stop_glide(&self) {
        if self.gliding.take().is_some() {
            self.dragged.set_if_changed(false);
        }
    }

    /// Whether the view is on its way to a place a surface that holds the content was asked to glide it to.
    pub(crate) fn gliding(&self) -> bool {
        self.gliding.get().is_some()
    }

    /// Hears where a surface that holds the content put it: a glide asked of it has arrived once the view stands within a pixel of where it was asked, the pixel a document rounds an offset to.
    pub(crate) fn reported(&self, x: f32, y: f32) {
        let (Some(to), Some(snap)) = (self.gliding.get(), self.snap.get()) else {
            return;
        };
        let at = match snap.axis {
            Axis::Horizontal => x,
            Axis::Vertical => y,
        };
        if (at - to).abs() < 1.0 {
            self.gliding.set(None);
            self.dragged.set_if_changed(false);
        }
    }

    /// Takes the view to the place it comes to rest at, let go of while moving `velocity` px a second along the offset, answering whether it took it: `false` where it comes to rest where its own motion stops it, which the area carries on as any fling.
    pub(crate) fn rest_after(&self, velocity: f32) -> bool {
        let Some(snap) = self.snap.get() else {
            return false;
        };
        let offset = self.offset(snap.axis);
        let landing = self.with_points(|points| {
            let along = points.along(offset.peek());
            let toward_end = velocity * points.travel.sign();
            points
                .landing(snap, along, toward_end)
                .map(|index| (index, points.offset_of(index)))
        });
        match landing.flatten() {
            Some((index, to)) => {
                self.go(index, to, true);
                true
            }
            None => {
                self.follow();
                false
            }
        }
    }

    /// Where a move of the view from `from` to `to` along the snapping axis comes to rest, for a key or a notch of the wheel: at the next place that way.
    pub(crate) fn toward(&self, from: f32, to: f32) -> f32 {
        let Some(snap) = self.snap.get() else {
            return to;
        };
        self.with_points(|points| {
            points.offset(points.toward(snap, points.along(from), points.along(to)))
        })
        .unwrap_or(to)
    }

    /// A notch of the wheel moving the view `delta` px along the offset, from where a settle under way was taking it: eased to the next place that way.
    pub(crate) fn notch(&self, delta: f32) {
        let Some(snap) = self.snap.get() else {
            return;
        };
        let offset = self.offset(snap.axis);
        let from = self
            .settle
            .borrow()
            .as_ref()
            .filter(|settle| settle.moving())
            .map_or_else(|| offset.peek(), |settle| settle.target());
        let to = self.toward(from, from + delta);
        let index = self.with_points(|points| points.nearest(points.along(to)));
        match index.flatten() {
            Some(index) => self.go(index, to, true),
            None => self.command(snap.axis, to, ScrollMotion::Jump),
        }
    }

    /// After a turn of the wheel that reports no end of its own: the view comes to rest once the wheel has rested [`WHEEL_REST`].
    pub(crate) fn rest_when_still(&self) {
        self.resting.call(());
    }

    /// Takes the view to the place `index`, over the theme's pace or at once.
    pub(crate) fn go_to(&self, index: usize, eased: bool) {
        let target = self.with_points(|points| {
            let index = index.min(points.len() - 1);
            (index, points.offset_of(index))
        });
        match target {
            Some((index, to)) => self.go(index, to, eased),
            None => {
                self.asked.set(Some(index));
                self.index.set_if_changed(index);
            }
        }
    }

    fn go(&self, index: usize, to: f32, eased: bool) {
        let Some(snap) = self.snap.get() else {
            return;
        };
        self.stop_settle();
        self.index.set_if_changed(index);
        let offset = self.offset(snap.axis);
        if (offset.peek() - to).abs() < SAME_PLACE {
            self.at_point.set(true);
            return;
        }
        self.at_point.set(false);
        let instantly = !eased || motion_core::plays_instantly();
        match (instantly, crate::conventions::scrolls_content()) {
            (true, _) => self.command(snap.axis, to, ScrollMotion::Jump),
            // The surface moves the content, and a settle moving the offset frame by frame would never reach it: it glides there over its own smooth scroll instead.
            (false, true) => {
                self.gliding.set(Some(to));
                self.command(snap.axis, to, ScrollMotion::Glide);
            }
            (false, false) => {
                let pace = reactive_core::untrack(|| use_theme_tokens().motion_long());
                *self.settle.borrow_mut() = Settle::start(offset, to, pace);
            }
        }
    }

    fn command(&self, axis: Axis, to: f32, motion: ScrollMotion) {
        let (x, y) = (self.offsets.0.peek(), self.offsets.1.peek());
        let (x, y) = match axis {
            Axis::Horizontal => (to, y),
            Axis::Vertical => (x, to),
        };
        command_offset(
            self.offsets.0,
            self.offsets.1,
            &self.commanded,
            ScrollTo { x, y, motion },
        );
    }

    /// Follows the view as it moves by anything but a settle or a hand: the place it rests at becomes the one it stands at or nearest.
    pub(crate) fn follow(&self) {
        let Some(snap) = self.snap.get() else {
            return;
        };
        if self.held.get() || self.settling() {
            return;
        }
        let offset = self.offset(snap.axis).peek();
        let Some((index, at_point)) = self
            .with_points(|points| {
                let along = points.along(offset);
                points
                    .nearest(along)
                    .map(|index| (index, points.at_place(along)))
            })
            .flatten()
        else {
            return;
        };
        self.index.set_if_changed(index);
        self.at_point.set(at_point);
    }

    /// Takes the places as the layout now has them: a view that stood at a place, or was on its way to one, stands at the place of the same item still, wherever the change moved it, and a place asked for before the places were known is gone to.
    pub(crate) fn relayout(&self, points: Points) {
        let items = points
            .places
            .iter()
            .flat_map(|place| place.items.iter().copied())
            .collect();
        self.items.set_if_changed(items);
        let count = points.len();
        let previous = self.points.borrow_mut().replace(points);
        self.count.set_if_changed(count);
        if count == 0 {
            return;
        }
        if let Some(asked) = self.asked.take() {
            self.go_to(asked, false);
            return;
        }
        if self.held.get() {
            return;
        }
        let index = self.index.peek();
        let kept = previous
            .filter(|_| self.settling() || self.at_point.get())
            .and_then(|previous| previous.places.get(index)?.items.first().copied());
        let Some(item) = kept else {
            self.follow();
            return;
        };
        let moved = self.with_points(|points| {
            let at = points
                .places
                .iter()
                .position(|place| place.items.contains(&item))
                .unwrap_or(index);
            (at, points.offset_of(at))
        });
        let Some((moved, to)) = moved else {
            self.go_to(index, false);
            return;
        };
        if let (Some(target), Some(snap)) = (self.gliding.get(), self.snap.get()) {
            self.index.set_if_changed(moved);
            if (to - target).abs() >= SAME_PLACE {
                self.gliding.set(Some(to));
                self.command(snap.axis, to, ScrollMotion::Glide);
            }
            return;
        }
        let settle = self
            .settle
            .borrow()
            .clone()
            .filter(|settle| settle.moving());
        match settle {
            Some(settle) => {
                self.index.set_if_changed(moved);
                let by = to - settle.target();
                if by != 0.0 {
                    settle.shift(by);
                }
            }
            None => self.go_to(moved, false),
        }
    }
}
