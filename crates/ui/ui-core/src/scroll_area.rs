//! The scroll viewport: offsets, scrollbars, the fling, and the content placed in a space of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use geometry_core::{Insets, LayoutGrid, Rect};
use i18n_core::Direction;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use motion_core::{Animated, Easing, tween};
use platform_core::{
    ConsumedKeys, Delivery, Event, Key, KeyPress, NamedKey, PointerButton, PointerSource,
    ScrollDelta,
};
use reactive_core::{
    AtDisposal, IntoReactive, Pace, Paced, ReactiveSource, ReadSignal, RwSignal, effect, signal,
    untrack,
};
use renderer_core::{BorderRadius, Color, EdgeFade, RectStyle, ScrollTo, ShapeStyle};
use theme_core::use_theme_tokens;
use ui_tree::{Component, EventResult, RenderNode, Segment};

use crate::context::layout_signal;
use crate::drag::{HeldStroke, HoldStroke, StrokeEvent};
use crate::focus::{self, FocusId};
use crate::focus_ring::{FocusRing, ring_of};
use crate::impl_leaf_widget;
use crate::input_region::{Answering, InputHandle, Placement};
use crate::kept::kept;
use crate::layout_item::{LayoutItem, mount_item_segment};
use crate::layout_leaf::LayoutLeaf;
use crate::pointer::{offset_pointer, through_cut};
use crate::surface_context::HomeSurface;

/// How a scroll area's bars are painted, and how wide they are. The default reads the theme's `scrollbar`, `scrollbar_width`, `scrollbar_inset` and `scrollbar_radius` each time the bars are drawn or grabbed; a style given to the area replaces it.
#[derive(Clone, Copy)]
pub struct ScrollbarStyle {
    /// The bar's fill color.
    pub color: Color,
    /// The bar's thickness, in logical pixels.
    pub width: f32,
    /// The gap between the bar and the edge of the area, in logical pixels.
    pub inset: f32,
    /// The bar's corner radius, in logical pixels.
    pub corner_radius: f32,
}

impl Default for ScrollbarStyle {
    fn default() -> Self {
        let tokens = use_theme_tokens();
        let width = tokens.scrollbar_width();
        let inset = tokens.scrollbar_inset();
        Self {
            color: tokens.scrollbar(),
            width,
            inset,
            corner_radius: tokens
                .scrollbar_radius()
                .min((width - inset) / 2.0)
                .max(0.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Axis {
    Vertical,
    Horizontal,
}

impl Axis {
    fn snap_size(self, grid: LayoutGrid, length: f32) -> f32 {
        match self {
            Self::Vertical => grid.snap_size_y(length),
            Self::Horizontal => grid.snap_size_x(length),
        }
    }

    fn snap_pos(self, grid: LayoutGrid, at: f32) -> f32 {
        match self {
            Self::Vertical => grid.snap_pos_y(at),
            Self::Horizontal => grid.snap_pos_x(at),
        }
    }
}

/// Shortest a thumb is allowed to get, so a very long document still leaves something to take hold of.
const MIN_THUMB: f32 = 24.0;

/// How far a scroll offset goes along one axis: from the offset that shows where the content starts to the one that shows where it ends.
///
/// Down the view and left to right, the start is the lower offset. Right to left, the content starts at the right edge and its line runs out past the left one, so the start is the higher offset and the end the lower, as a document's own scroll counts it: the view opens at the start, and content added at the end leaves it where it was.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Travel {
    start: f32,
    end: f32,
}

impl Travel {
    /// Along an axis where a view `view` long looks onto content running from `near` to `far`, from the near side, or, `from_far`, from the far one.
    fn of(view: f32, near: f32, far: f32, from_far: bool) -> Self {
        let length = scroll_range(view, far - near);
        match from_far {
            false => Self {
                start: near,
                end: near + length,
            },
            true => Self {
                start: far - view,
                end: far - view - length,
            },
        }
    }

    /// Before the content is laid out: from where a view opens, as far as anything asks.
    fn unbounded(from_far: bool) -> Self {
        Self {
            start: 0.0,
            end: if from_far {
                f32::NEG_INFINITY
            } else {
                f32::INFINITY
            },
        }
    }

    pub(crate) fn start(self) -> f32 {
        self.start
    }

    pub(crate) fn end(self) -> f32 {
        self.end
    }

    pub(crate) fn lowest(self) -> f32 {
        self.start.min(self.end)
    }

    pub(crate) fn highest(self) -> f32 {
        self.start.max(self.end)
    }

    pub(crate) fn length(self) -> f32 {
        (self.end - self.start).abs()
    }

    pub(crate) fn clamp(self, at: f32) -> f32 {
        at.clamp(self.lowest(), self.highest())
    }

    /// `at`, kept from going back past the start; how far toward the end it may go is left to the content, which may still be growing.
    fn not_before_start(self, at: f32) -> f32 {
        match self.start <= self.end {
            true => at.max(self.start),
            false => at.min(self.start),
        }
    }

    /// How far along from the start to the end `at` is, from `0.0` to `1.0`; `0.0` when there is nowhere to go.
    fn progress(self, at: f32) -> f32 {
        let span = self.end - self.start;
        if span == 0.0 {
            return 0.0;
        }
        ((at - self.start) / span).clamp(0.0, 1.0)
    }

    /// Whether an offset at `at` has room to move as a wheel `delta` asks: a positive delta moves it toward the lower offset.
    pub(crate) fn has_room(self, at: f32, delta: f32) -> bool {
        (delta > 0.0 && at > self.lowest()) || (delta < 0.0 && at < self.highest())
    }

    /// `1.0` where the offset grows toward the end, `-1.0` where it falls toward it, right to left across.
    pub(crate) fn sign(self) -> f32 {
        match self.start <= self.end {
            true => 1.0,
            false => -1.0,
        }
    }

    /// How far from the start toward the end the offset `at` is.
    pub(crate) fn along(self, at: f32) -> f32 {
        (at - self.start) * self.sign()
    }

    /// The offset `along` from the start toward the end.
    pub(crate) fn at_along(self, along: f32) -> f32 {
        self.start + along * self.sign()
    }
}

/// [`travels`] once `viewport` and `content` are laid out, and before then from where a view opens, as far as anything asks: a zero rect is not laid out yet, and bounding an offset by it would throw away one kept from before.
fn laid_out_travels(viewport: Rect, content: Rect, direction: Direction) -> (Travel, Travel) {
    match viewport.height > 0.0 && content.height > 0.0 {
        true => travels(viewport, content, direction),
        false => (
            Travel::unbounded(direction.is_rtl()),
            Travel::unbounded(false),
        ),
    }
}

/// Where content laid out at `content` across a view `view` wide lands once it is laid out in the other direction: the same line from the view's other edge.
fn mirrored_across(content: Rect, view: f32) -> Rect {
    Rect::new(
        view - (content.x + content.width),
        content.y,
        content.width,
        content.height,
    )
}

/// How far an offset goes across and down for content `content`, in the space its offset indexes into, seen through `viewport`, read in `direction`.
pub(crate) fn travels(viewport: Rect, content: Rect, direction: Direction) -> (Travel, Travel) {
    (
        Travel::of(
            viewport.width,
            content.x,
            content.x + content.width,
            direction.is_rtl(),
        ),
        Travel::of(
            viewport.height,
            content.y,
            content.y + content.height,
            false,
        ),
    )
}

/// Where a scrollbar's thumb sits along one axis, and the room it has to travel.
///
/// One description read by both the drawing and the pointer: a thumb hit-tested against geometry worked out a second time is a thumb that can be drawn in one place and grabbed in another.
struct Thumb {
    start: f32,
    length: f32,
    room: f32,
    offsets: Travel,
}

impl Thumb {
    /// `None` when the content fits, which is when there is no bar to draw or to grab. On a surface that quantizes the thumb is whole cells long and starts on one, like every other box, so it keeps its size as it travels. It stands toward the lower edge at the lower offset, so right to left it opens at the right, where the content starts.
    fn of(
        axis: Axis,
        grid: LayoutGrid,
        origin: f32,
        viewport: f32,
        content: f32,
        offsets: Travel,
        scroll: f32,
    ) -> Option<Self> {
        if offsets.length() <= 0.0 {
            return None;
        }
        let length = axis
            .snap_size(grid, (viewport / content * viewport).max(MIN_THUMB))
            .min(viewport);
        let room = (viewport - length).max(0.0);
        let along = (scroll - offsets.lowest()) / offsets.length();
        Some(Self {
            start: axis.snap_pos(grid, origin + along * room),
            length,
            room,
            offsets,
        })
    }

    fn holds(&self, at: f32) -> bool {
        at >= self.start && at < self.start + self.length
    }

    /// The offset that would put the thumb's near edge at `start`.
    fn scroll_for(&self, origin: f32, start: f32) -> f32 {
        if self.room <= 0.0 {
            return self.offsets.start;
        }
        self.offsets
            .clamp(self.offsets.lowest() + (start - origin) / self.room * self.offsets.length())
    }
}

/// Where the vertical bar runs: along the edge a line runs toward, the right, or right to left the left, as a document and every platform put their own.
fn vertical_lane(viewport: Rect, width: f32, direction: Direction) -> (f32, f32) {
    match direction {
        Direction::Ltr => (
            viewport.x + viewport.width - width,
            viewport.x + viewport.width,
        ),
        Direction::Rtl => (viewport.x, viewport.x + width),
    }
}

struct Bars {
    viewport: Rect,
    offset: (f32, f32),
    content: Rect,
    travels: (Travel, Travel),
    direction: Direction,
}

/// Whether the bar along `axis` has a step of the surface beside what `viewport` shows. In a viewport a single row or column of cells across, it would stand over all of the content and take the pointer from it.
fn has_lane(viewport: Rect, axis: Axis) -> bool {
    let grid = crate::layout_grid();
    grid.is_unit()
        || match axis {
            Axis::Horizontal => viewport.height > grid.y(),
            Axis::Vertical => viewport.width > grid.x(),
        }
}

/// Where the thumbs of `bars` are drawn, down and across, each `None` while the content fits along its axis or there is no lane for the bar.
fn thumb_rects(bars: &Bars, scrollbar_style: &ScrollbarStyle) -> [Option<Rect>; 2] {
    let Bars {
        viewport,
        offset: (scroll_x, scroll_y),
        content: extent,
        travels: (across, down),
        direction,
    } = *bars;
    let (lane_from, _) = vertical_lane(viewport, scrollbar_style.width, direction);
    let bar_x = match direction {
        Direction::Ltr => lane_from,
        Direction::Rtl => lane_from + scrollbar_style.inset,
    };
    let vbar = Thumb::of(
        Axis::Vertical,
        crate::layout_grid(),
        viewport.y,
        viewport.height,
        extent.height,
        down,
        scroll_y,
    )
    .filter(|_| has_lane(viewport, Axis::Vertical))
    .map(|thumb| {
        Rect::new(
            bar_x,
            thumb.start,
            scrollbar_style.width - scrollbar_style.inset,
            thumb.length,
        )
    });
    let hbar = Thumb::of(
        Axis::Horizontal,
        crate::layout_grid(),
        viewport.x,
        viewport.width,
        extent.width,
        across,
        scroll_x,
    )
    .filter(|_| has_lane(viewport, Axis::Horizontal))
    .map(|thumb| {
        Rect::new(
            thumb.start,
            viewport.y + viewport.height - scrollbar_style.width,
            thumb.length,
            scrollbar_style.width - scrollbar_style.inset,
        )
    });
    [vbar, hbar]
}

fn draw_thumb(thumb: Option<Rect>, scrollbar_style: &ScrollbarStyle) -> RenderNode {
    thumb.map_or(RenderNode::Empty, |rect| {
        RenderNode::rect(
            rect,
            RectStyle::default()
                .with_fill(scrollbar_style.color)
                .with_radius(BorderRadius::all(scrollbar_style.corner_radius)),
        )
    })
}

const BARS_IDLE: Duration = Duration::from_millis(1000);
const BARS_FADE: Duration = Duration::from_millis(200);

/// How much of a scroll area's bars shows. Floating over the content, at rest they keep out of its way: they come up as the area opens, while the content moves, while the pointer is on a bar's lane and while a bar is held, and fade once nothing has kept them up for [`BARS_IDLE`]. Bars given room of their own stay up.
#[derive(Clone)]
struct BarPresence {
    shown: Animated<f32>,
    up: Rc<Cell<bool>>,
    held: Rc<Cell<bool>>,
    stays: Rc<Cell<bool>>,
    fade: Paced<()>,
}

impl BarPresence {
    fn new() -> Self {
        let shown = Animated::new(0.0, tween(BARS_FADE, Easing::EaseOut));
        let (up, held) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let fade = Pace::debounce(BARS_IDLE).run(AtDisposal::Cancel, {
            let (up, held) = (Rc::clone(&up), Rc::clone(&held));
            move |()| {
                if !held.get() {
                    up.set(false);
                    shown.retarget(0.0);
                }
            }
        });
        Self {
            shown,
            up,
            held,
            stays: Rc::default(),
            fade,
        }
    }

    fn stay_up(&self) {
        self.stays.set(true);
        self.fade.cancel();
        self.up.set(true);
    }

    fn shown(&self) -> f32 {
        match self.stays.get() {
            true => 1.0,
            false => self.shown.get(),
        }
    }

    /// Whether the bars are up or on their way up: only then is a press on a lane theirs, so a tap at a hidden bar's edge reaches the content under it.
    fn is_up(&self) -> bool {
        self.up.get()
    }

    fn wake(&self) {
        self.shown.retarget(1.0);
        self.up.set(true);
        if !self.stays.get() {
            self.fade.call(());
        }
    }

    fn hold(&self, held: bool) {
        if self.held.replace(held) != held {
            self.wake();
        }
    }
}

/// How one scroll area's offset is moving other than by being set outright.
#[derive(Default)]
struct Motion {
    /// The wheel notches still being covered, one per axis.
    glide_x: Option<Rc<crate::fling::Glide>>,
    glide_y: Option<Rc<crate::fling::Glide>>,
    /// What the gesture in progress is doing across and down, so its end can carry it on.
    velocity_x: crate::fling::GestureVelocity,
    velocity_y: crate::fling::GestureVelocity,
    /// Whether the gesture in progress has moved this area's content, so its end has a place to come to rest at.
    moved: bool,
}

impl Motion {
    fn record_gesture(&mut self, delta_x: f32, delta_y: f32) {
        self.velocity_x.record(delta_x);
        self.velocity_y.record(delta_y);
        self.moved = true;
    }

    fn forget_gesture(&mut self) {
        self.velocity_x.clear();
        self.velocity_y.clear();
        self.moved = false;
    }
}

impl Motion {
    /// Ends both. Whatever is taking the offset over is now the one that says where it goes, and a glide finishing afterwards would drag it back to where the wheel had asked for.
    fn stop_glides(&mut self) {
        for glide in [self.glide_x.take(), self.glide_y.take()]
            .into_iter()
            .flatten()
        {
            glide.stop();
        }
    }
}

fn glide_axis(
    slot: &mut Option<Rc<crate::fling::Glide>>,
    offset: RwSignal<f32>,
    delta: f32,
    travel: Travel,
) {
    if delta == 0.0 {
        return;
    }
    let bounds = (travel.lowest(), travel.highest());
    if let Some(glide) = slot.as_ref()
        && glide.extend(delta, bounds)
    {
        return;
    }
    *slot = crate::fling::Glide::start(offset, offset.peek() + delta, bounds);
}

/// A surface that quantizes would otherwise draw the content at one offset and click it at another.
fn snapped_offset(x: f32, y: f32) -> (f32, f32) {
    let grid = crate::layout_grid();
    (grid.snap_pos_x(x), grid.snap_pos_y(y))
}

/// Whether `node`, or a box it is in within its scroll's content, is held off its place by sticking to an edge of the view, across and down.
fn held_by_sticking(node: NodeId) -> (bool, bool) {
    std::iter::successors(Some(node), |node| layout_reactive::parent(*node))
        .map(layout_reactive::sticky_displacement)
        .fold((false, false), |held, (dx, dy)| {
            (held.0 || dx != 0.0, held.1 || dy != 0.0)
        })
}

/// Read by the drawing, the pointer mapping and the input region alike, so all three agree on where the content sits.
fn content_origin(viewport: Rect, scroll_x: f32, scroll_y: f32) -> (f32, f32) {
    let (sx, sy) = snapped_offset(scroll_x, scroll_y);
    (viewport.x - sx, viewport.y - sy)
}

fn handle_scroll_event(core: &mut ScrollCore, event: &Event, viewport: Rect) -> EventResult {
    let direction = core.direction();
    let (scroll_x, scroll_y) = (core.scroll_x, core.scroll_y);
    let (extent, wheel_scrolls_sideways) = (core.extent, core.wheel_scrolls_sideways);
    let content = &core.content;
    let commanded = &core.commanded;
    let snap = &core.snap;
    let held = core.press_active;
    let motion = &mut core.motion;
    if let Event::Scrolled {
        delta,
        x,
        y,
        delivery,
    } = event
    {
        // A document has already scrolled the box under the wheel and says so with `BoxScrolled`; answering here too would move the offset twice for one turn.
        if *delivery == Delivery::Document {
            return EventResult::Ignored;
        }
        // Outside this viewport the wheel is an ancestor's to handle.
        if !viewport.contains(*x as f32, *y as f32) {
            return EventResult::Ignored;
        }
        // Offered to the content first, in content space, so an inner scroll area under the pointer consumes it first.
        let (origin_x, origin_y) = content_origin(viewport, scroll_x.get(), scroll_y.get());
        let inner = offset_pointer(event, origin_x as f64, origin_y as f64);
        if content
            .borrow_mut()
            .on_event(inner.as_ref().unwrap_or(event))
            == EventResult::Handled
        {
            return EventResult::Handled;
        }
        let (delta_x, delta_y) = delta.pixels();
        let extent = extent.get();
        let (across, down) = travels(viewport, extent, direction);
        // Turning the wheel toward the user moves on toward the end, which right to left is leftward.
        let (delta_x, delta_y) = match (wheel_scrolls_sideways && down.length() <= 0.0, direction) {
            (true, Direction::Ltr) => (delta_x + delta_y, 0.0),
            (true, Direction::Rtl) => (delta_x - delta_y, 0.0),
            (false, _) => (delta_x, delta_y),
        };
        // An area with no room left the way the wheel turns hands it on, so a code block that only scrolls sideways, or a list already at its end, lets the page around it scroll.
        if !across.has_room(scroll_x.peek(), delta_x) && !down.has_room(scroll_y.peek(), delta_y) {
            return EventResult::Ignored;
        }
        let to = (
            across.clamp(scroll_x.peek() - delta_x),
            down.clamp(scroll_y.peek() - delta_y),
        );
        // A notch says how far, never how fast, and nothing says when the wheel is let go of, so it is no gesture to carry on.
        let notch = matches!(delta, ScrollDelta::Lines { .. });
        // Here rather than where the event arrived: this is where the scroll is known to be this area's. Recorded earlier, an outer area built up the speed of a gesture its content had consumed.
        match notch {
            true => motion.forget_gesture(),
            false => motion.record_gesture(delta_x, delta_y),
        }
        // A surface that holds the content has to be asked for every offset, which an easing or a fling moving it frame by frame never does, so a drag the area carries itself goes straight there.
        if crate::conventions::scrolls_content() {
            command_offset(scroll_x, scroll_y, commanded, ScrollTo::at(to.0, to.1));
            return EventResult::Handled;
        }
        // A notch is the one scroll worth easing across. A trackpad and a finger report pixels already traveled, and animating those would animate a movement that has happened.
        let eased = ui_tree::smooth_wheel() && notch;
        let snapping = snap.gestures_on();
        let mut to = to;
        if let Some(axis) = snapping {
            let (offset, step, aim) = match axis {
                crate::Axis::Horizontal => (scroll_x, -delta_x, &mut to.0),
                crate::Axis::Vertical => (scroll_y, -delta_y, &mut to.1),
            };
            match (eased, notch) {
                _ if step == 0.0 => {}
                (true, _) => snap.notch(step),
                (false, true) => *aim = snap.toward(offset.peek(), *aim),
                (false, false) => snap.interrupt(),
            }
        }
        let snaps_by_notch = |axis: crate::Axis| eased && snapping == Some(axis);
        if !snaps_by_notch(crate::Axis::Horizontal) {
            match eased {
                true => glide_axis(&mut motion.glide_x, scroll_x, -delta_x, across),
                false => scroll_x.set(to.0),
            }
        }
        if !snaps_by_notch(crate::Axis::Vertical) {
            match eased {
                true => glide_axis(&mut motion.glide_y, scroll_y, -delta_y, down),
                false => scroll_y.set(to.1),
            }
        }
        // A wheel or a touchpad that never says its gesture ended still comes to rest, once it stops turning.
        if snapping.is_some() && !notch && !held {
            snap.rest_when_still();
        }
        return EventResult::Handled;
    }

    through_cut(event, viewport, |event| {
        let (origin_x, origin_y) = content_origin(viewport, scroll_x.get(), scroll_y.get());
        let adjusted = offset_pointer(event, origin_x as f64, origin_y as f64);
        content
            .borrow_mut()
            .on_event(adjusted.as_ref().unwrap_or(event))
    })
}

pub(crate) struct ScrollCore {
    extent: ReadSignal<Rect>,
    scroll_x: RwSignal<f32>,
    scroll_y: RwSignal<f32>,
    // Shared between event dispatch (borrow_mut) and the content segment (borrow). The content is its own segment, so a scroll tick rewrites the transform without re-flattening it.
    content: Rc<RefCell<Box<dyn LayoutItem>>>,
    content_segment: Rc<Segment>,
    scrollbar_style: Option<ScrollbarStyle>,
    // Finger travel accumulated while a pointer is pressed. Content children see coords pinned under the finger and cannot detect the scroll themselves, so past `TAP_SLOP` the area cancels their pending tap and long press, and tells the boxes around it the stroke scrolled. Gated on `press_active`, so a wheel scroll never cancels anything.
    press_active: bool,
    gesture_scroll: f32,
    tap_canceled: bool,
    /// The ones carrying on right now across and down, if any. Held so a hand on the screen can stop them.
    flings: [Option<Rc<crate::fling::Fling>>; 2],
    /// Where the content comes to rest, when it comes to rest at snap points.
    snap: Rc<crate::scroll_snap::ScrollSnap>,
    motion: Motion,
    /// The bar a pointer has hold of, and where along the thumb it took hold.
    bar_drag: Option<(Axis, f32)>,
    /// An offset this widget is *asking* for, on a surface that holds the content itself.
    ///
    /// There the offset travels the other way almost always: the compositor scrolls, and `BoxScrolled` tells this widget where the content ended up. Moving the signal alone would be overruled by the very next offset the surface reports — which is why the bar could not be dragged there at all. So it is published instead, on the element, and the backend puts the box where this says it should be.
    ///
    /// Shared with every [`ScrollViewport`] handed out for this area, so a reveal asked for from the content reaches the surface the same way a dragged bar does.
    commanded: Commanded,
    /// Whether this is the surface's primary scroll. See [`LayoutScrollArea::into_primary`].
    primary: bool,
    /// Whether a vertical turn of the wheel moves the content sideways while it has nowhere to go vertically. See [`LayoutScrollArea::wheel_scrolls_sideways`].
    wheel_scrolls_sideways: bool,
    /// Whether the view fades toward each edge past which there is more of the content. See [`LayoutScrollArea::fade_edges`].
    fades: bool,
    /// Whether a mouse dragging the content moves it as a finger does. See [`LayoutScrollArea::drag_scrolls`].
    drag_scrolls: bool,
    /// Whether the area draws no bars over its view. See [`LayoutScrollArea::bars_hidden`].
    bars_hidden: bool,
    /// The mouse press a drag of the content started from, and where it last moved it, while one is held.
    mouse_drag: Option<MouseDrag>,
    bars: BarPresence,
    lane_hovered: bool,
    /// The direction the area is read in, which decides the side its vertical bar runs along and where its content starts across.
    direction: Rc<dyn Fn() -> Direction>,
    /// Where the view stays while the content changes, which a hand on the view holds where it is.
    place: Rc<crate::scroll_place::ScrollPlace>,
}

/// The offset a scroll area is asking a surface that holds its content for. See [`ScrollCore::commanded`].
pub(crate) type Commanded = Rc<std::cell::Cell<Option<ScrollTo>>>;

/// Puts an offset where a scroll area wants it, wherever the content actually is.
///
/// The signals are the whole of it on a target that draws the content at the offset. Where the surface holds the content instead, the signals only *record* where the surface put it, so the surface has to be asked as well, and told whether to go there at once or glide there over its own smooth scroll.
pub(crate) fn command_offset(
    scroll_x: RwSignal<f32>,
    scroll_y: RwSignal<f32>,
    commanded: &Commanded,
    to: ScrollTo,
) {
    let ScrollTo { x, y, .. } = to;
    // One batch, with the request in it: outside one, each write redraws the area at once, and the first redraw would take the request before the second axis had moved, leaving the frame that is drawn last without it.
    reactive_core::batch(|| {
        if crate::conventions::scrolls_content() {
            commanded.set(Some(to));
        }
        if scroll_x.peek() != x {
            scroll_x.set(x);
        }
        if scroll_y.peek() != y {
            scroll_y.set(y);
        }
    });
}

/// A mouse press on the content of a scroll that [drag scrolls](LayoutScrollArea::drag_scrolls), for as long as the button is held.
struct MouseDrag {
    pressed: (f64, f64),
    last: (f64, f64),
    /// Where the view stood as the press landed, which is where giving the drag up puts it back.
    found: (f32, f32),
    /// The drag it became once it moved past the threshold.
    stroke: Option<MouseStroke>,
}

struct MouseStroke {
    canceled: Rc<Cell<bool>>,
    _held: HeldStroke,
}

impl MouseDrag {
    fn is_canceled(&self) -> bool {
        self.stroke
            .as_ref()
            .is_some_and(|stroke| stroke.canceled.get())
    }
}

impl ScrollCore {
    /// Adopts externally-created scroll offset signals, so a caller can hand those same signals to the content it builds (see [`LayoutScrollArea::new_with`]). Fresh signals give an independent scroll.
    fn with_offsets(
        extent: ReadSignal<Rect>,
        content: Box<dyn LayoutItem>,
        (scroll_x, scroll_y): (RwSignal<f32>, RwSignal<f32>),
        commanded: Commanded,
        direction: Rc<dyn Fn() -> Direction>,
        snap: Rc<crate::scroll_snap::ScrollSnap>,
        place: Rc<crate::scroll_place::ScrollPlace>,
    ) -> Self {
        let content = Rc::new(RefCell::new(content));
        let content_segment = mount_item_segment(Rc::clone(&content));
        let bars = BarPresence::new();
        let woken = bars.clone();
        effect(move || {
            scroll_x.get();
            scroll_y.get();
            woken.wake();
        });
        Self {
            extent,
            scroll_x,
            scroll_y,
            content,
            content_segment,
            scrollbar_style: None,
            press_active: false,
            gesture_scroll: 0.0,
            tap_canceled: false,
            flings: [None, None],
            snap,
            motion: Motion::default(),
            bar_drag: None,
            commanded,
            primary: false,
            wheel_scrolls_sideways: false,
            fades: false,
            drag_scrolls: false,
            mouse_drag: None,
            bars_hidden: false,
            bars,
            lane_hovered: false,
            direction,
            place,
        }
    }

    fn scrollbar_style(&self) -> ScrollbarStyle {
        self.scrollbar_style.unwrap_or_default()
    }

    fn direction(&self) -> Direction {
        (self.direction)()
    }

    fn travels(&self, viewport: Rect, content: Rect) -> (Travel, Travel) {
        travels(viewport, content, self.direction())
    }

    fn command(&self, x: f32, y: f32) {
        self.snap.stop_glide();
        command_offset(
            self.scroll_x,
            self.scroll_y,
            &self.commanded,
            ScrollTo::at(x, y),
        );
    }

    /// Where the surface shows its own bar for this scroll, and Telar's would be a second one: the primary scroll on a surface that holds the content is the page's own scroll.
    fn draws_bars(&self) -> bool {
        !self.bars_hidden && !(self.primary && crate::conventions::scrolls_content())
    }

    /// The offset this widget is asking the surface for, carried by every frame until the surface says where the box went.
    ///
    /// Not taken by the first frame that carries it: the area can be drawn again before a frame ships — a row typed in moves the layout, and the layout redraws the area — and a request taken by a drawing that was never shown never reached the surface. Left standing it asks for no more than the offset this widget already holds, since every move of that offset either makes a new request, is the surface reporting one ([`follow`](Self::follow), which drops it), or is a clamp that holds the request inside the content too.
    fn pending_command(&self) -> Option<ScrollTo> {
        self.commanded.get()
    }

    /// [`ScrollCore::command`] for one axis, leaving the other where it is.
    fn command_axis(&self, axis: Axis, to: f32) {
        match axis {
            Axis::Vertical => self.command(self.scroll_x.peek(), to),
            Axis::Horizontal => self.command(to, self.scroll_y.peek()),
        }
    }

    // Both write the offsets they read, so both `peek` them: a caller may be inside an effect, where a reactive read would subscribe that effect to its own correction.
    fn scroll_to_top(&mut self, viewport: Rect) {
        // Whatever was still gliding was gliding through the page being left.
        self.catch_all();
        let (across, down) = laid_out_travels(viewport, self.extent.peek(), self.direction());
        self.command(across.start(), down.start());
    }

    /// Takes the offset a surface that scrolls for itself has already applied.
    ///
    /// `peek` on both, and not for tidiness: this runs while the app is dispatching, and a reactive read here would subscribe whatever is running to an offset it is about to be told again.
    fn follow(&mut self, x: f32, y: f32) {
        // Where the content is beats where this widget was about to ask it to be: a fling is a scroll reported a frame late, and a stale request stops it dead.
        let asked = self.commanded.take();
        // The surface went where it was asked to, to the pixel it rounds an offset to.
        if asked.is_some_and(|asked| (asked.y - y).abs() <= 1.0) {
            self.place.laid_at(self.scroll_y.peek(), y);
        }
        self.snap.reported(x, y);
        if self.scroll_x.peek() != x {
            self.scroll_x.set(x);
        }
        if self.scroll_y.peek() != y {
            self.scroll_y.set(y);
        }
    }

    /// Ends any fling where it stands.
    fn catch_fling(&mut self) {
        for fling in self.flings.iter_mut().filter_map(Option::take) {
            fling.stop();
        }
    }

    /// Stops everything moving on its own. What a hand on the screen does, and what a jump to an offset somebody asked for does.
    fn catch_all(&mut self) {
        self.catch_fling();
        self.motion.stop_glides();
        self.snap.interrupt();
    }

    /// Takes hold of a bar under `(x, y)`, or pages toward a press on its track. `false` when the press landed somewhere else and belongs to the content.
    fn grab_bar(&mut self, viewport: Rect, x: f32, y: f32) -> bool {
        if !self.draws_bars() || !self.bars.is_up() || !viewport.contains(x, y) {
            return false;
        }
        let content = self.extent.get();
        let (across, down) = self.travels(viewport, content);
        let width = self.scrollbar_style().width;
        let (lane_from, lane_to) = vertical_lane(viewport, width, self.direction());
        let on_vertical = has_lane(viewport, Axis::Vertical) && x >= lane_from && x < lane_to;
        let on_horizontal =
            has_lane(viewport, Axis::Horizontal) && y >= viewport.y + viewport.height - width;

        // The vertical bar wins the corner they share, matching where it is drawn.
        let (axis, along, origin, extent, content_extent, offsets, offset) = if on_vertical {
            (
                Axis::Vertical,
                y,
                viewport.y,
                viewport.height,
                content.height,
                down,
                self.scroll_y,
            )
        } else if on_horizontal {
            (
                Axis::Horizontal,
                x,
                viewport.x,
                viewport.width,
                content.width,
                across,
                self.scroll_x,
            )
        } else {
            return false;
        };

        let Some(thumb) = Thumb::of(
            axis,
            crate::layout_grid(),
            origin,
            extent,
            content_extent,
            offsets,
            offset.get(),
        ) else {
            return false;
        };
        self.catch_all();
        if thumb.holds(along) {
            self.bar_drag = Some((axis, along - thumb.start));
            self.bars.hold(true);
        } else {
            let by = if along < thumb.start { -extent } else { extent };
            self.command_axis(axis, offsets.clamp(offset.get() + by));
        }
        true
    }

    /// Keeps the bars up while the pointer is on a lane a bar runs in, so one can be found and taken hold of before it is grabbed.
    fn follow_lane(&mut self, event: &Event, viewport: Rect) {
        let on_lane = match event {
            Event::PointerMoved { x, y, .. } => self.on_lane(viewport, *x as f32, *y as f32),
            Event::CursorLeft => false,
            _ => return,
        };
        if on_lane != self.lane_hovered {
            self.lane_hovered = on_lane;
            self.bars.hold(on_lane || self.bar_drag.is_some());
        }
    }

    fn on_lane(&self, viewport: Rect, x: f32, y: f32) -> bool {
        if !self.draws_bars() || !viewport.contains(x, y) {
            return false;
        }
        let content = self.extent.get();
        let width = self.scrollbar_style().width;
        let (wide, tall) = overflow_axes(viewport, content);
        let (lane_from, lane_to) = vertical_lane(viewport, width, self.direction());
        (tall && has_lane(viewport, Axis::Vertical) && x >= lane_from && x < lane_to)
            || (wide
                && has_lane(viewport, Axis::Horizontal)
                && y >= viewport.y + viewport.height - width)
    }

    fn drag_bar(&mut self, viewport: Rect, x: f32, y: f32) {
        let Some((axis, grab)) = self.bar_drag else {
            return;
        };
        let content = self.extent.get();
        let (across, down) = self.travels(viewport, content);
        let (along, origin, extent, content_extent, offsets, offset) = match axis {
            Axis::Vertical => (
                y,
                viewport.y,
                viewport.height,
                content.height,
                down,
                self.scroll_y,
            ),
            Axis::Horizontal => (
                x,
                viewport.x,
                viewport.width,
                content.width,
                across,
                self.scroll_x,
            ),
        };
        if let Some(thumb) = Thumb::of(
            axis,
            crate::layout_grid(),
            origin,
            extent,
            content_extent,
            offsets,
            offset.get(),
        ) {
            self.command_axis(axis, thumb.scroll_for(origin, along - grab));
        }
    }

    /// Carries the gesture on, if it was still going when it ended. Only a gesture this area moved the content for has a speed to carry on at: one a document scrolled with its own physics records none, and comes to rest by itself. Along an axis it snaps on, the content comes to rest at a point instead, unless it comes to rest where its own motion stops it. On a surface that holds the content, the surface glides it to where it comes to rest over its own smooth scroll.
    fn launch_fling(&mut self, viewport: Rect) {
        // The offset grows as the content moves up, the opposite sign to the gesture.
        let velocity = (
            -self.motion.velocity_x.take(),
            -self.motion.velocity_y.take(),
        );
        let moved = std::mem::take(&mut self.motion.moved);
        let snapping = self.snap.snap().map(|snap| snap.axis).filter(|_| moved);
        let (across, down) = self.travels(viewport, self.extent.peek());
        let glides = crate::conventions::scrolls_content();
        let snap = &self.snap;
        let mut landed = [false, false];
        let (content, direction) = (self.extent, Rc::clone(&self.direction));
        let place = Rc::clone(&self.place);
        let mut fling = |axis: crate::Axis, offset: RwSignal<f32>, velocity: f32| {
            if snapping == Some(axis) && snap.rest_after(velocity) {
                landed[match axis {
                    crate::Axis::Horizontal => 0,
                    crate::Axis::Vertical => 1,
                }] = true;
                return None;
            }
            match glides {
                true => None,
                false => {
                    let (direction, place) = (Rc::clone(&direction), Rc::clone(&place));
                    let room = move || {
                        let (across, down) = travels(viewport, content.peek(), direction());
                        match axis {
                            crate::Axis::Horizontal => (across.lowest(), across.highest()),
                            crate::Axis::Vertical => {
                                let ahead = place.ahead().unwrap_or(down.lowest());
                                (down.lowest(), down.highest().max(ahead))
                            }
                        }
                    };
                    crate::fling::Fling::start(offset, velocity, room)
                }
            }
        };
        self.flings = [
            fling(crate::Axis::Horizontal, self.scroll_x, velocity.0),
            fling(crate::Axis::Vertical, self.scroll_y, velocity.1),
        ];
        if glides && moved {
            let coasted =
                |offset: RwSignal<f32>, velocity: f32, travel: Travel, landed: bool| match landed {
                    true => offset.peek(),
                    false => travel.clamp(offset.peek() + crate::fling::coast(velocity)),
                };
            let x = coasted(self.scroll_x, velocity.0, across, landed[0]);
            let y = coasted(self.scroll_y, velocity.1, down, landed[1]);
            if (x - self.scroll_x.peek()).abs() >= 0.5 || (y - self.scroll_y.peek()).abs() >= 0.5 {
                command_offset(
                    self.scroll_x,
                    self.scroll_y,
                    &self.commanded,
                    ScrollTo::gliding(x, y),
                );
            }
        }
        if !self.snap.gliding() {
            self.snap.drag(false);
        }
    }

    fn clamp_scroll(&mut self, viewport: Rect) {
        // The content resized under it, so the ground it was traveling over is gone.
        self.catch_all();
        let (across, down) = laid_out_travels(viewport, self.extent.peek(), self.direction());
        let clamped_x = across.clamp(self.scroll_x.peek());
        let clamped_y = down.clamp(self.scroll_y.peek());
        if self.scroll_x.peek() != clamped_x {
            self.scroll_x.set(clamped_x);
        }
        let y = self.scroll_y.peek();
        if y != clamped_y {
            self.scroll_y.set(clamped_y);
            self.place.laid_at(y, clamped_y);
        }
    }

    /// Where what is drawn over the content at `rect` goes so that it stays put: where the surface scrolls, the content moves under it and takes it along, so it is drawn at the content's offset and comes out standing still.
    fn standing_still(&self, rect: Rect) -> Rect {
        if !crate::conventions::scrolls_content() {
            return rect;
        }
        let (across, down) = (self.scroll_x.get(), self.scroll_y.get());
        Rect::new(rect.x + across, rect.y + down, rect.width, rect.height)
    }

    /// What the area draws over `viewport`, the keyboard's ring standing `ring` in from its edges while it shows, and how the area fades toward its edges: drawn into the content here, or, where the surface scrolls the content itself, left to the surface to apply.
    fn drawn(&self, viewport: Rect, ring: Option<f32>) -> (RenderNode, Option<EdgeFade>) {
        let scroll_x = self.scroll_x.get();
        let scroll_y = self.scroll_y.get();
        let extent = self.extent.get();
        // Nowhere, on a target that scrolls for itself: it has already moved the content, and displacing it again would scroll it twice. The offset is still held, because hit-testing, anchored overlays and `visible_rect` all read it.
        let owns_scroll = crate::conventions::scrolls_content();
        let (dx, dy) = if owns_scroll {
            (0.0, 0.0)
        } else {
            content_origin(viewport, scroll_x, scroll_y)
        };
        let scrollable = RenderNode::clip(
            viewport,
            BorderRadius::zero(),
            [RenderNode::translate(
                dx,
                dy,
                [self.content_segment.boundary()],
            )],
        );
        // Telar's bar on every target: a native one takes width out of the box and layout never reserved it.
        let bar_viewport = self.standing_still(crate::element::painted_within(viewport));
        let shown = match self.draws_bars() {
            true => self.bars.shown(),
            false => 0.0,
        };
        let mut style = self.scrollbar_style();
        style.color.a *= shown;
        let thumbs = match shown > 0.0 {
            true => {
                let bars = Bars {
                    viewport: bar_viewport,
                    offset: (scroll_x, scroll_y),
                    content: extent,
                    travels: self.travels(viewport, extent),
                    direction: self.direction(),
                };
                thumb_rects(&bars, &style)
            }
            false => [None, None],
        };
        let fade = self
            .fades
            .then(|| {
                let bars = thumbs.iter().flatten().map(|at| {
                    let on_view = Rect::new(
                        at.x - bar_viewport.x,
                        at.y - bar_viewport.y,
                        at.width,
                        at.height,
                    );
                    (on_view, shown)
                });
                let ring = ring.into_iter().flat_map(|reach| {
                    crate::scroll_fade::frame(viewport.width, viewport.height, reach)
                        .map(|strip| (strip, 1.0))
                });
                self.edge_fade(viewport, extent, bars.chain(ring).collect())
            })
            .flatten();
        let scrollable = match &fade {
            Some(fade) if !owns_scroll => crate::scroll_fade::through(fade, viewport, scrollable),
            _ => scrollable,
        };
        if !self.draws_bars() {
            return (scrollable, fade);
        }
        let [vbar, hbar] = thumbs.map(|thumb| draw_thumb(thumb, &style));
        (RenderNode::group([scrollable, vbar, hbar]), fade)
    }

    /// How the view fades toward its edges over `content`, with `whole` drawn over it, placed from its top-left corner with how much of what lies under each the fade leaves whole. `None` before it is laid out, and while nothing runs on past any edge.
    fn edge_fade(
        &self,
        viewport: Rect,
        content: Rect,
        whole: Vec<(Rect, f32)>,
    ) -> Option<EdgeFade> {
        if viewport.height <= 0.0 || content.height <= 0.0 {
            return None;
        }
        crate::scroll_fade::edge_fade(
            viewport,
            (self.scroll_x.get(), self.scroll_y.get()),
            self.travels(viewport, content),
            use_theme_tokens().scroll_fade(),
            whole,
        )
    }

    fn on_event(&mut self, event: &Event, viewport: Rect) -> EventResult {
        self.follow_lane(event, viewport);
        match event {
            // A press on a scrollbar is the bar's, not the content's: a button under the thumb must not take the click that grabbed it.
            Event::PointerPressed { x, y, .. } if self.grab_bar(viewport, *x as f32, *y as f32) => {
                self.place.hold(true);
                return EventResult::Handled;
            }
            Event::PointerMoved { x, y, .. } if self.bar_drag.is_some() => {
                self.drag_bar(viewport, *x as f32, *y as f32);
                return EventResult::Handled;
            }
            Event::PointerReleased { .. } if self.bar_drag.is_some() => {
                self.let_go_of_bar();
                return EventResult::Handled;
            }
            // The release of what was held may never come, so a bar is let go of here and a hand on the content leaves it where it stands.
            Event::FocusChanged { is_focused: false } => {
                if self.bar_drag.is_some() {
                    self.let_go_of_bar();
                }
                if self.press_active {
                    self.motion.forget_gesture();
                    self.let_go_of_content(viewport);
                    if self.snap.gestures_on().is_some() {
                        self.snap.rest_after(0.0);
                    }
                }
                self.mouse_drag = None;
            }
            // A new press starts a fresh tap candidate; forget the prior gesture's accumulated scroll.
            Event::PointerPressed { x, y, .. } => {
                self.press_active = true;
                self.place.hold(viewport.contains(*x as f32, *y as f32));
                self.gesture_scroll = 0.0;
                self.tap_canceled = false;
                // A hand on the screen stops whatever was still moving, and stops it where it stands.
                self.catch_all();
                self.motion.forget_gesture();
                self.snap.hold();
            }
            // A drag that ends while still moving does not stop where it was let go of. Every area hears a release, so one of a press made elsewhere ends nothing here.
            Event::PointerReleased { .. } if self.press_active => {
                if self.mouse_drag.as_ref().is_some_and(MouseDrag::is_canceled) {
                    self.motion.forget_gesture();
                }
                self.let_go_of_content(viewport);
            }
            // Anything scrolling now owns the offset, so what was coasting does not. This also keeps a platform running its own inertia from having Telar's added on top.
            Event::Scrolled {
                delta,
                x,
                y,
                delivery,
            } => {
                self.catch_fling();
                if *delivery == Delivery::Document && viewport.contains(*x as f32, *y as f32) {
                    self.snap.stop_glide();
                }
                // While a pointer is down, once the finger passes the slop this gesture is a scroll and not a tap: cancel the content's pending press once, since it sees pinned coords and cannot tell on its own.
                if self.press_active && !self.tap_canceled {
                    let (dx, dy) = delta.pixels();
                    self.gesture_scroll += (dx * dx + dy * dy).sqrt();
                    if self.gesture_scroll > platform_core::TAP_SLOP {
                        self.tap_canceled = true;
                        self.content.borrow_mut().on_event(&Event::CursorLeft);
                        crate::press::scrolled();
                    }
                }
            }
            // Fingers off the touchpad. A touch-screen drag ends with a release instead, which is why both arms end here.
            Event::ScrollEnded { .. } => self.launch_fling(viewport),
            _ => {}
        }
        match self.drag_scrolls {
            true => self.mouse_drag_event(event, viewport),
            false => handle_scroll_event(self, event, viewport),
        }
    }

    fn let_go_of_bar(&mut self) {
        self.bar_drag = None;
        self.place.hold(false);
        self.bars.hold(self.lane_hovered);
        if self.snap.gestures_on().is_some() {
            self.snap.rest_after(0.0);
        }
    }

    fn let_go_of_content(&mut self, viewport: Rect) {
        self.press_active = false;
        self.place.hold(false);
        self.snap.let_go();
        self.launch_fling(viewport);
    }

    /// Holds the stroke the mouse is dragging the content with, so that giving it up puts the view back at `found`.
    fn hold_content(&self, found: (f32, f32)) -> MouseStroke {
        let canceled = Rc::new(Cell::new(false));
        let (scroll_x, scroll_y) = (self.scroll_x, self.scroll_y);
        let (commanded, snap) = (Rc::clone(&self.commanded), Rc::clone(&self.snap));
        let told = Rc::clone(&canceled);
        let held = HoldStroke::of(PointerButton::Primary).hold(move |heard| {
            if heard == StrokeEvent::Canceled {
                told.set(true);
                command_offset(
                    scroll_x,
                    scroll_y,
                    &commanded,
                    ScrollTo::at(found.0, found.1),
                );
                snap.let_go();
                snap.rest_after(0.0);
            }
        });
        MouseStroke {
            canceled,
            _held: held,
        }
    }

    /// What the mouse does to a scroll that [drag scrolls](LayoutScrollArea::drag_scrolls): a press on its content that nothing inside drags is held, and once the pointer has moved past the drag threshold it moves the content as a finger does, through the same path, so the press is no longer the content's and the release comes to rest as a lifted finger does. Escape, another button or the window losing focus puts the content back where the press found it.
    fn mouse_drag_event(&mut self, event: &Event, viewport: Rect) -> EventResult {
        match *event {
            Event::PointerPressed {
                x,
                y,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                ..
            } if viewport.contains(x as f32, y as f32) => {
                let found = (self.scroll_x.peek(), self.scroll_y.peek());
                let (result, claimed) =
                    crate::drag::claimed(|| handle_scroll_event(self, event, viewport));
                if !claimed {
                    self.mouse_drag = Some(MouseDrag {
                        pressed: (x, y),
                        last: (x, y),
                        found,
                        stroke: None,
                    });
                    crate::drag::claim();
                }
                result
            }
            Event::PointerMoved {
                x,
                y,
                source: PointerSource::Mouse,
            } => match self.mouse_drag.take() {
                Some(drag) if drag.is_canceled() => {
                    self.mouse_drag = Some(drag);
                    EventResult::Handled
                }
                Some(drag)
                    if drag.stroke.is_some()
                        || (x - drag.pressed.0).hypot(y - drag.pressed.1)
                            >= f64::from(crate::input_region::DRAG_THRESHOLD) =>
                {
                    let (pressed, last) = (drag.pressed, drag.last);
                    let stroke = drag.stroke.unwrap_or_else(|| self.hold_content(drag.found));
                    self.mouse_drag = Some(MouseDrag {
                        last: (x, y),
                        stroke: Some(stroke),
                        ..drag
                    });
                    self.snap.drag(true);
                    // At the press, where the content was taken hold of: the pointer may well have left the view since.
                    let scrolled = Event::Scrolled {
                        delta: ScrollDelta::Pixels {
                            x: (x - last.0) as f32,
                            y: (y - last.1) as f32,
                        },
                        x: pressed.0,
                        y: pressed.1,
                        delivery: Delivery::Direct,
                    };
                    self.on_event(&scrolled, viewport);
                    EventResult::Handled
                }
                resting => {
                    self.mouse_drag = resting;
                    handle_scroll_event(self, event, viewport)
                }
            },
            Event::PointerReleased { .. } => {
                self.mouse_drag = None;
                handle_scroll_event(self, event, viewport)
            }
            _ => handle_scroll_event(self, event, viewport),
        }
    }
}

// Closure-viewport fixture exercising ScrollCore directly; LayoutScrollArea is the only public scroll area.
#[cfg(test)]
struct ScrollArea {
    viewport: Box<dyn Fn() -> Rect>,
    core: ScrollCore,
}

#[cfg(test)]
impl ScrollArea {
    fn new(viewport: impl Fn() -> Rect + 'static, content: Box<dyn LayoutItem>) -> Self {
        let node = content.layout_node();
        let extent = layout_signal(node).expect("content node not registered in ctx");
        let offsets = (signal(0.0), signal(0.0));
        let commanded = Commanded::default();
        let snap = crate::scroll_snap::ScrollSnap::new(
            node,
            offsets,
            commanded.clone(),
            extent,
            signal(Insets::default()),
        );
        Self {
            viewport: Box::new(viewport),
            core: ScrollCore::with_offsets(
                extent,
                content,
                offsets,
                commanded,
                Rc::new(crate::context::use_direction),
                snap,
                Rc::new(crate::scroll_place::ScrollPlace::new(true)),
            ),
        }
    }
}

#[cfg(test)]
impl Component for ScrollArea {
    fn view(&self) -> RenderNode {
        self.core.drawn((self.viewport)(), None).0
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.core.on_event(event, (self.viewport)())
    }
}

/// A handle to the enclosing scroll area's live viewport, handed to the content builder by [`LayoutScrollArea::new_with`]. Because a scroll area places its content as a root of its own, every descendant's tracked rect is already in the same content-local space the scroll offset indexes into — so `visible` is a plain rect overlap, no scroll-transform math.
#[derive(Clone)]
pub struct ScrollViewport {
    area: NodeId,
    offset_x: ReadSignal<f32>,
    offset_y: ReadSignal<f32>,
    rect: ReadSignal<Rect>,
    set_x: RwSignal<f32>,
    set_y: RwSignal<f32>,
    commanded: Commanded,
    /// How far short of each edge of the view a reveal stops. See [`arrival_margin`](Self::arrival_margin).
    arrival: RwSignal<Insets>,
    /// All that the area scrolls, the content and the padding around it, known once the builder has returned the content.
    extent: Rc<std::cell::Cell<Option<ReadSignal<Rect>>>>,
    snap: Rc<crate::scroll_snap::ScrollSnap>,
    place: Rc<crate::scroll_place::ScrollPlace>,
}

impl ScrollViewport {
    pub(crate) fn place(&self) -> &crate::scroll_place::ScrollPlace {
        &self.place
    }

    /// Whether the signals this viewport reads and writes are still there: not once the owner that made the scroll is disposed.
    pub(crate) fn is_alive(&self) -> bool {
        self.set_x.is_alive() && self.set_y.is_alive() && self.rect.is_alive()
    }

    /// Asks for the offset `(x, y)` as it stands, already within the content.
    pub(crate) fn command(&self, x: f32, y: f32) {
        command_offset(self.set_x, self.set_y, &self.commanded, ScrollTo::at(x, y));
    }

    /// Moves the view by `by` along with the rows `list` moves under it, so what it shows stays where it is: how far down it may go is left to the layout, which may still be to come.
    pub(crate) fn carry(&self, list: NodeId, by: f32) {
        let (x, y) = self.peek_offset();
        let to = self.bounds().1.not_before_start(y + by);
        self.place.carried(list, y, to);
        self.command(x, to);
    }

    /// Leaves the view on `row`, a box of `list`, whose items changed, and where the layout to come starts it, wherever else what is around it moves it.
    pub(crate) fn keep(&self, list: NodeId, row: Option<(NodeId, f32)>) {
        self.place.keep(list, row, self.set_y.peek());
    }

    /// Takes over from whoever was bringing something into the view, from where it is now.
    pub(crate) fn head(&self) -> crate::scroll_place::Heading {
        self.place.head(self.set_y.peek())
    }

    /// Whether the view is where `heading` has it, as [`ScrollPlace::is_heading`](crate::scroll_place::ScrollPlace::is_heading) says.
    pub(crate) fn is_heading(&self, heading: &crate::scroll_place::Heading) -> bool {
        self.place.is_heading(heading, self.set_y.peek())
    }

    /// Subscribes the caller to where the view and its content are laid out, and to how far short of its edges a reveal stops.
    pub(crate) fn follow_layout(&self) {
        self.rect.get();
        self.arrival.get();
        if let Some(extent) = self.extent.get() {
            extent.get();
        }
    }

    /// Whether the view comes to rest at snap points, which keep the item it rests at in view by themselves.
    pub(crate) fn snaps(&self) -> bool {
        self.snap.snap().is_some()
    }

    /// Scrolls to the end of the content down the view, leaving the view where it is across. A scroll that [follows its end](LayoutScrollArea::follow_end) takes it up again there. Asked before the scroll is laid out, the view opens at the end.
    pub fn scroll_to_end(&self) {
        let Some((_, down)) = self.placed_travels().filter(|_| self.place.opened()) else {
            self.place.open_at_end();
            return;
        };
        self.scroll_to(self.set_x.peek(), down.end());
    }

    /// Whether the view is following the end of its content, read reactively: `true` while it is at the end of a scroll that [follows it](LayoutScrollArea::follow_end), so content that grows stays in view; `false` once the reader or the app has moved it away, and on a scroll that does not follow its end.
    pub fn following(&self) -> bool {
        self.place.following().get()
    }

    /// The live scroll offset `(x, y)` in content-local px.
    pub fn offset(&self) -> (ReadSignal<f32>, ReadSignal<f32>) {
        (self.offset_x, self.offset_y)
    }

    /// How far through its whole scroll range this viewport is along `axis`, from `0.0` at the start to `1.0` at the end, read reactively. `0.0` while the content fits and there is nothing to scroll. Across, the start is the side the text starts from, so right to left a view opened at the right is at `0.0`.
    ///
    /// A scroll timeline: the progress that stands for the page as a whole, where [`scroll_progress_signal`](crate::scroll_progress_signal) is one box's passage through the view.
    pub fn progress(&self, axis: crate::Axis) -> f32 {
        let Some(content) = self.extent.get() else {
            return 0.0;
        };
        let direction = crate::inherit::use_direction_at(self.area);
        let (across, down) = travels(self.rect.get(), content.get(), direction);
        match axis {
            crate::Axis::Vertical => down.progress(self.offset_y.get()),
            crate::Axis::Horizontal => across.progress(self.offset_x.get()),
        }
    }

    /// The padding the area keeps around its content, as last laid out, without subscribing. It scrolls with the content, and a box that sticks to an edge of the view sticks inside it.
    pub(crate) fn padding(&self) -> Insets {
        layout_reactive::box_model(self.area)
            .map(|area| area.padding)
            .unwrap_or_default()
    }

    /// The scroll area's own box, in the layout its parent lays out.
    pub fn area(&self) -> NodeId {
        self.area
    }

    /// Scrolls so `item` starts at the viewport's top edge, as far as the content allows, and brings it into view across. Where a link to a place on the page leaves the reader: at the start of that place, not at whichever edge is nearest. A place too near the end to reach the top edge leaves the view at the end of the content, never past it. Across, a place wider than the view shows its start, the side the text starts from.
    ///
    /// The top edge is the one the [`arrival_margin`](Self::arrival_margin) leaves, so a place arrived at under a bar fixed over the page starts just below the bar.
    ///
    /// Returns the offset asked for, or `None` when `item` has not been laid out. `peek`s for the same reason as [`reveal`](Self::reveal).
    pub fn reveal_at_start(&self, item: NodeId) -> Option<(f32, f32)> {
        let item = layout_signal(item)?.get();
        let viewport = self.rect.get();
        if viewport.height <= 0.0 {
            return None;
        }
        let margin = self.arrival.get();
        let target = (
            self.across_to(item),
            self.bounds().1.clamp(item.y - margin.top),
        );
        self.scroll_to(target.0, target.1);
        Some(target)
    }

    /// The offset across that brings `item` into view, the least distance from where it is now, a place wider than the view shown from the side the text starts from.
    pub(crate) fn across_to(&self, item: Rect) -> f32 {
        let (margin, view, at) = (
            self.arrival.peek(),
            self.rect.peek().width,
            self.set_x.peek(),
        );
        let to_left = item.x - margin.left;
        let to_right = item.x + item.width - view + margin.right;
        let x = match self.peek_direction() {
            Direction::Ltr if to_left < at => to_left,
            Direction::Ltr if to_right > at => to_right.min(to_left),
            Direction::Rtl if to_right > at => to_right,
            Direction::Rtl if to_left < at => to_left.max(to_right),
            _ => at,
        };
        self.bounds().0.clamp(x)
    }

    /// Scrolls so the middle of `item` is at the middle of the view, as far as the content allows: where a strip keeps the item chosen in it, whichever way it reads. The middle is that of the view the [`arrival_margin`](Self::arrival_margin) leaves.
    ///
    /// Returns the offset asked for, or `None` when `item` has not been laid out. `peek`s for the same reason as [`reveal`](Self::reveal).
    pub fn reveal_at_center(&self, item: NodeId) -> Option<(f32, f32)> {
        let item = layout_signal(item)?.get();
        let viewport = self.rect.get();
        if viewport.height <= 0.0 {
            return None;
        }
        let margin = self.arrival.get();
        let centered = |start: f32, size: f32, view: f32, before: f32, after: f32| {
            start + size / 2.0 - (before + (view - before - after) / 2.0)
        };
        let (across, down) = self.bounds();
        let target = (
            across.clamp(centered(
                item.x,
                item.width,
                viewport.width,
                margin.left,
                margin.right,
            )),
            down.clamp(centered(
                item.y,
                item.height,
                viewport.height,
                margin.top,
                margin.bottom,
            )),
        );
        self.scroll_to(target.0, target.1);
        Some(target)
    }

    /// The furthest down the view can be scrolled, from the content as last laid out, or `None` before the content and the viewport have been: nowhere for content that fits but for the pixel a laid-out viewport can lose to it. Read reactively, so what says there is more below hears rows arrive under a view that stands as it did.
    ///
    /// An offset set while the content was taller, such as one aimed at the end of a list whose unbuilt rows were guessed too tall, is past this until something clamps it.
    pub fn max_offset_y(&self) -> Option<f32> {
        self.rect.get();
        self.extent.get()?.get();
        self.peek_travels().map(|(_, down)| down.end())
    }

    /// How far the view can be scrolled across and down, from the content and the viewport as last laid out, without subscribing; `None` before both have been.
    pub(crate) fn peek_travels(&self) -> Option<(Travel, Travel)> {
        let content = self.extent.get()?.peek();
        let viewport = self.rect.peek();
        (content.height > 0.0 && viewport.height > 0.0)
            .then(|| travels(viewport, content, self.peek_direction()))
    }

    /// [`peek_travels`](Self::peek_travels) once the viewport and the content are placed, an empty content too: one with no height still has the width its column stretches to, and is where a transcript starts.
    pub(crate) fn placed_travels(&self) -> Option<(Travel, Travel)> {
        let content = self.extent.get()?.peek();
        let viewport = self.rect.peek();
        (viewport.height > 0.0 && (content.width > 0.0 || content.height > 0.0))
            .then(|| travels(viewport, content, self.peek_direction()))
    }

    /// [`peek_travels`](Self::peek_travels), or before the content and the viewport are laid out, from where a view opens as far as anything asks.
    fn bounds(&self) -> (Travel, Travel) {
        let content = self.extent.get().map(|content| content.peek());
        laid_out_travels(
            self.rect.peek(),
            content.unwrap_or_default(),
            self.peek_direction(),
        )
    }

    /// The direction the area is read in, without subscribing.
    fn peek_direction(&self) -> Direction {
        reactive_core::untrack(|| crate::inherit::use_direction_at(self.area))
    }

    /// Where this viewport is scrolled to right now, without subscribing.
    pub fn peek_offset(&self) -> (f32, f32) {
        (self.set_x.peek(), self.set_y.peek())
    }

    /// Scrolls the minimum distance needed to bring `item` fully into view, leaving `margin` px of breathing room at whichever edge it entered from. A no-op when the item is already visible, or short of it by no more than the pixel a laid-out viewport can lose to its content.
    ///
    /// The view's edges are the ones the [`arrival_margin`](Self::arrival_margin) leaves, so a selection followed up a list never ends under a bar drawn over its top.
    ///
    /// An item held against an edge by a box that [sticks](LayoutStyle::sticky) there, itself or one it is in, is in view that way already, so nothing moves along that axis.
    ///
    /// This is what keyboard navigation needs and what a scroll offset alone cannot express: moving a selection down a list should follow it, without yanking the view when the item was on screen all along. `item` must be a node inside this scroll's content, so its tracked rect shares the content-local space the offset indexes into.
    pub fn reveal(&self, item: NodeId, margin: f32) {
        let Some(item_rect) = layout_signal(item) else {
            return;
        };
        self.reveal_apart_from(item_rect.get(), margin, held_by_sticking(item));
    }

    /// [`reveal`](Self::reveal) for a part of the content no node stands for — the caret of an editor, a row a virtual list has not built — given in the content-local space the offset indexes into.
    pub fn reveal_rect(&self, item: Rect, margin: f32) {
        self.reveal_apart_from(item, margin, (false, false));
    }

    /// [`reveal_rect`](Self::reveal_rect), leaving the view where it is across or down where `held` says so.
    fn reveal_apart_from(&self, item: Rect, margin: f32, held: (bool, bool)) {
        let viewport = self.rect.get();
        let arrival = self.arrival.get();

        let reveal_axis =
            |offset: f32, span: f32, start: f32, size: f32, (before, after): (f32, f32)| -> f32 {
                let end = start + size + margin + after;
                if start - margin - before < offset {
                    start - margin - before
                } else if scroll_range(span, end - offset) > 0.0 {
                    end - span
                } else {
                    offset
                }
            };

        // `peek` is load-bearing here: the natural caller is an effect ("keep the selected row in view"), and a reactive read of the offset would subscribe it to the signal it writes, dragging the view back on every manual scroll. The item and viewport rects are inputs, so re-running when those move is correct.
        let (at_x, at_y) = (self.set_x.peek(), self.set_y.peek());
        let (across, down) = self.bounds();
        let x = across.not_before_start(reveal_axis(
            at_x,
            viewport.width,
            item.x,
            item.width,
            (arrival.left, arrival.right),
        ));
        let y = down.not_before_start(reveal_axis(
            at_y,
            viewport.height,
            item.y,
            item.height,
            (arrival.top, arrival.bottom),
        ));
        let x = if held.0 { at_x } else { x };
        let y = if held.1 { at_y } else { y };
        if (x, y) != (at_x, at_y) {
            self.scroll_to(x, y);
        }
    }

    /// Where `held`, a part of the content, stands among what is laid out around the area, as far as the view is scrolled now: the part of it the view shows, or all of it while it shows none. Without subscribing.
    pub(crate) fn around(&self, held: Rect) -> Rect {
        let view = self.rect.peek();
        let (x, y) = self.peek_offset();
        let stands = Rect::new(
            view.x + held.x - x,
            view.y + held.y - y,
            held.width,
            held.height,
        );
        stands.intersect(view).unwrap_or(stands)
    }

    /// How far short of each edge of the view a reveal stops, read reactively: the strip along each edge that something drawn over the view covers, such as a bar fixed over the page. [`reveal_at_start`](Self::reveal_at_start) and [`reveal`](Self::reveal) leave it, an anchor arrived at lands below it, and a document makes it the scroller's `scroll-padding` so the browser's own scrolling into view does too.
    ///
    /// Zero unless declared ([`LayoutScrollArea::arrival_margin`], [`ScrollPage::arrival_margin`](crate::ScrollPage::arrival_margin), `scroll arrival_margin:` in a view) or, for a page, derived from the layers fixed over it.
    pub fn arrival_margin(&self) -> Insets {
        self.arrival.get()
    }

    /// [`arrival_margin`](Self::arrival_margin) without subscribing.
    pub(crate) fn peek_arrival_margin(&self) -> Insets {
        self.arrival.peek()
    }

    /// The live viewport rect; its `width`/`height` are the visible window's size.
    pub fn rect(&self) -> ReadSignal<Rect> {
        self.rect
    }

    /// Puts the view back where the content starts: at the top, and on the side the text starts from.
    ///
    /// For content that has been *replaced* rather than resized — a page swapped for another one — which is the one thing the scroll area cannot tell on its own: a shorter page is clamped back into range automatically, but only the caller knows that what is in the viewport is now a different thing, and that being three screens down someone else's page is not where the reader left off.
    ///
    /// `peek` for the same reason as [`reveal`](Self::reveal), and this is where it bites hardest: "the page changed" is noticed by an effect, so a reactive read of the offset would make every wheel tick re-run the effect that puts the offset back — the viewport pinned to the top for good.
    pub fn scroll_to_top(&self) {
        let (across, down) = self.bounds();
        self.scroll_to(across.start(), down.start());
    }

    /// Scrolls to `(x, y)` in content-local px, clamped to the content like any other scroll. Right to left the content starts at the right, and an offset across falls below zero toward its end, as a document counts it.
    ///
    /// Prefer [`reveal`](Self::reveal) when what matters is that something is on screen; this is for a position that was saved and is being given back, such as the page offset a history entry kept. It `peek`s for the same reason `reveal` does.
    pub fn scroll_to(&self, x: f32, y: f32) {
        let (across, down) = self.bounds();
        command_offset(
            self.set_x,
            self.set_y,
            &self.commanded,
            ScrollTo::at(across.not_before_start(x), down.not_before_start(y)),
        );
    }

    /// Which of its snap points the view rests at, read reactively: counted from the first one a reader comes to, the one it is taken to once a gesture ends, and the nearest while it rests between two. `0` on a scroll that does not [`snap`](LayoutScrollArea::snap).
    pub fn snapped(&self) -> usize {
        self.snap.index()
    }

    /// How many snap points the scroll has, read reactively: one for each item of its content, items that come to rest at the same place counting once, so a row whose last items all fit in the view has fewer than it has items. `0` on a scroll that does not [`snap`](LayoutScrollArea::snap).
    pub fn snap_count(&self) -> usize {
        self.snap.count()
    }

    /// Takes the view to snap point `index`, or to the last one past them, over the theme's `motion_long`, at once under reduced motion. Asked before the scroll is laid out, the view opens there. Does nothing on a scroll that does not [`snap`](LayoutScrollArea::snap).
    pub fn snap_to(&self, index: usize) {
        if self.snap.snap().is_some() {
            self.snap.go_to(index, true);
        }
    }
}

/// Two handles are the same viewport when they are handles to one scroll area.
impl PartialEq for ScrollViewport {
    fn eq(&self, other: &Self) -> bool {
        self.area == other.area
    }
}

/// Taffy-layout viewport; always valid as a `LayoutItem`, so no panic is possible.
///
/// A Tab stop of its own, which the keyboard scrolls, while its content overflows and nothing inside it is a stop: see [`stop_label`](Self::stop_label) for what a reader hears there, and [`stop`](Self::stop) for a scroller that is the control itself.
pub struct LayoutScrollArea {
    leaf: LayoutLeaf,
    home: HomeSurface,
    core: ScrollCore,
    // Needed because the content is placed as a root of its own, with no parent link to the viewport.
    _input: InputHandle,
    _relayout: layout_reactive::RelayoutHook,
    viewport: ScrollViewport,
    arrival: RwSignal<Insets>,
    declared_arrival: RwSignal<Option<ArrivalRule>>,
    follows_arrival: bool,
    // `None` once primary: the page scroll is the window's, scrolled with nothing focused rather than by a stop of its own.
    focus: Option<FocusId>,
    host: Option<Host>,
}

/// What a scroll area that is a control of its own keeps: see [`LayoutScrollArea::control`].
struct Host {
    role: Rc<dyn Fn() -> focus::Role>,
    presented: bool,
    ring: Option<RingRule>,
    keys: Option<KeyRule>,
}

/// The ring a control scroll area wears while the keyboard is what reached it, or none, in place of the theme's.
type RingRule = Box<dyn Fn() -> Option<FocusRing>>;

/// What a control scroll area does with a key pressed while it holds focus: whether it took it.
type KeyRule = Box<dyn Fn(&Key) -> bool>;

/// What a scroll's arrival margin is declared as.
type ArrivalRule = Rc<dyn Fn() -> Insets>;

impl LayoutScrollArea {
    /// A viewport onto `content` that scrolls it on both axes: what a view's `scroll` builds. Several children go in as one [`Container::column`](crate::Container::column), as a view wraps them; [`new_with`](Self::new_with) hands the content the live viewport a `virtual` loop needs, [`new_kept`](Self::new_kept) is `keep:` and [`arrival_margin`](Self::arrival_margin) is `arrival_margin:`.
    pub fn new(
        layout_style: LayoutStyle,
        content: Box<dyn LayoutItem>,
    ) -> Result<Self, LayoutError> {
        Self::new_with(layout_style, move |_| Ok(content))
    }

    /// Like [`new`](Self::new), but the content is built with access to this scroll's live [`ScrollViewport`], so descendants can gate work (e.g. lazy asset loading) on whether they are currently on screen. The offset/viewport signals are created BEFORE `build` runs, so the content it returns can capture them — resolving the ordering bind where the scroll is built from its own content yet the content needs the scroll's signals.
    pub fn new_with<F>(layout_style: LayoutStyle, build: F) -> Result<Self, LayoutError>
    where
        F: FnOnce(ScrollViewport) -> Result<Box<dyn LayoutItem>, LayoutError>,
    {
        Self::assemble(layout_style, (signal(0.0), signal(0.0)), true, build)
    }

    /// A scroll area whose position the *surface* keeps under `key`, so it survives a rebuild of the tree.
    ///
    /// The usual spelling of [`new_keeping`](Self::new_keeping): a remounted view — a shell following a config edit, a page rebuilt under the same window — reopens where the reader left it instead of snapping to the top. `key` names this viewport among everything else the surface keeps, so two scroll areas on one surface need two keys (see [`kept`]).
    pub fn new_kept<F>(
        key: &'static str,
        layout_style: LayoutStyle,
        build: F,
    ) -> Result<Self, LayoutError>
    where
        F: FnOnce(ScrollViewport) -> Result<Box<dyn LayoutItem>, LayoutError>,
    {
        let mut fresh = false;
        let offset = kept(key, || {
            fresh = true;
            (signal(0.0f32), signal(0.0f32))
        });
        Self::assemble(layout_style, offset, fresh, build)
    }

    /// Like [`new_with`](Self::new_with), but against offset signals the *caller* owns — so the scroll position can outlive this widget.
    ///
    /// For a tree that is rebuilt while its surface stays (a shell following a config edit, a view remounted under the same window): a scroll area built with fresh signals starts at the top every time, which reads as the list jumping back under the reader's hands. Hand it the same pair on every build and the view is where they left it, which is also why it does not [open](Self::open_at) anywhere else. [`new_kept`](Self::new_kept) is this with the surface holding the pair.
    pub fn new_keeping<F>(
        layout_style: LayoutStyle,
        offset: (RwSignal<f32>, RwSignal<f32>),
        build: F,
    ) -> Result<Self, LayoutError>
    where
        F: FnOnce(ScrollViewport) -> Result<Box<dyn LayoutItem>, LayoutError>,
    {
        Self::assemble(layout_style, offset, false, build)
    }

    /// The scroll over `offset`, which opens where [`open_at`](Self::open_at) tells it while `fresh`, and otherwise where the offset already is.
    fn assemble<F>(
        layout_style: LayoutStyle,
        offset: (RwSignal<f32>, RwSignal<f32>),
        fresh: bool,
        build: F,
    ) -> Result<Self, LayoutError>
    where
        F: FnOnce(ScrollViewport) -> Result<Box<dyn LayoutItem>, LayoutError>,
    {
        let leaf = LayoutLeaf::scroll(layout_style)?;
        let place = Rc::new(crate::scroll_place::ScrollPlace::new(fresh));
        let (scroll_x, scroll_y) = offset;
        let commanded = Commanded::default();
        let arrival = signal(Insets::default());
        let snap = crate::scroll_snap::ScrollSnap::new(
            leaf.node,
            (scroll_x, scroll_y),
            commanded.clone(),
            leaf.rect,
            arrival,
        );
        let handed = ScrollViewport {
            area: leaf.node,
            offset_x: scroll_x.read_only(),
            offset_y: scroll_y.read_only(),
            rect: leaf.rect,
            set_x: scroll_x,
            set_y: scroll_y,
            commanded: commanded.clone(),
            arrival,
            extent: Rc::default(),
            snap: Rc::clone(&snap),
            place: Rc::clone(&place),
        };
        let content = {
            let _scope = reactive_core::owner_scope();
            reactive_core::provide_context(handed.clone());
            build(handed.clone())?
        };
        let content_node = content.layout_node();
        let extent = layout_reactive::set_scroll_content(leaf.node, content_node)?;
        // What the content inherits now runs on through the area to what is around it.
        crate::inherit::restructured();
        handed.extent.set(Some(extent));
        snap.hold_extent(extent);
        place.hold_content(content_node);
        let relayout = {
            let viewport = handed.clone();
            layout_reactive::on_relayout(move || {
                if viewport.is_alive() {
                    crate::scroll_place::after_layout(&viewport);
                }
            })
        };
        crate::scroll_viewports::register(content_node, handed.clone());

        let (viewport, area) = (leaf.rect, leaf.node);

        // Everything deciding where the start and the end are moves underneath the offset: the content's size, the viewport's and the direction it is read in. Clamped from an effect because neither is an input event — left to the next wheel tick, the transform pushes the content out of the clip and the viewport shows nothing until it is touched.
        // A flip of the direction arrives before the layout that lays the content out the other way, so the offset is carried across at once, as far from the start as it was, against the content mirrored as that layout will place it; asked of the surface too, since a document scrolls its own box.
        {
            let viewport = leaf.rect;
            let (scroll_x, scroll_y) = (scroll_x, scroll_y);
            let commanded = commanded.clone();
            let settled = Rc::clone(&place);
            let read_as = Cell::new(None);
            effect(move || {
                let vp = viewport.get();
                let content = extent.get();
                let direction = crate::inherit::use_direction_at(area);
                // A zero rect is "not laid out yet", not "empty": clamping against it would throw away an offset the caller kept, one flush before the layout that justifies it.
                if vp.height <= 0.0 || content.height <= 0.0 {
                    return;
                }
                let y = scroll_y.peek();
                if let Some((was, before)) = read_as.get().filter(|(was, _)| *was != direction) {
                    let mirrored = mirrored_across(before, vp.width);
                    let along = travels(vp, before, was).0.along(scroll_x.peek());
                    let (across, down) = travels(vp, mirrored, direction);
                    read_as.set(Some((direction, mirrored)));
                    command_offset(
                        scroll_x,
                        scroll_y,
                        &commanded,
                        ScrollTo::at(
                            across.clamp(across.at_along(along)),
                            down.clamp(scroll_y.peek()),
                        ),
                    );
                    settled.laid_at(y, scroll_y.peek());
                    return;
                }
                read_as.set(Some((direction, content)));
                let (across, down) = travels(vp, content, direction);
                // `peek`, not `get`: this effect writes those signals, and reading them would re-run it for its own correction.
                let (x, to) = (across.clamp(scroll_x.peek()), down.clamp(y));
                if scroll_x.peek() != x {
                    scroll_x.set(x);
                }
                if y != to {
                    scroll_y.set(to);
                    settled.laid_at(y, to);
                }
                if let Some(asked) = commanded.get() {
                    commanded.set(Some(ScrollTo {
                        x: across.clamp(asked.x),
                        y: down.clamp(asked.y),
                        ..asked
                    }));
                }
            });
        }

        // The snapped offset, as the content is drawn at, so a sticky box on a quantized surface is pinned exactly where the viewport's edge is.
        effect(move || {
            let vp = viewport.get();
            if vp.width <= 0.0 || vp.height <= 0.0 {
                return;
            }
            let (x, y) = snapped_offset(scroll_x.get(), scroll_y.get());
            crate::context::set_sticky_view(content_node, Rect::new(x, y, vp.width, vp.height));
        });

        let mut input = InputHandle::new();
        input.answer(leaf.node, leaf.rect, Answering::Watches);
        input.link(content_node, leaf.node, false);
        input.place(
            content_node,
            Placement::Offset(Rc::new(move || {
                content_origin(viewport.peek(), scroll_x.peek(), scroll_y.peek())
            })),
        );
        input.place(
            content_node,
            Placement::Clip(Rc::new(move || Some(viewport.peek()))),
        );

        let focus = focus::next_id();
        focus::register_scroller(focus, leaf.node, move || {
            overflows(viewport.peek(), extent.peek())
        });
        let scrolled = leaf.rect;
        focus::declare_keys(
            focus,
            Rc::new(move |_: &focus::Role| Some(scrolling_keys(scrolled.get(), extent.get()))),
        );

        Ok(Self {
            leaf,
            home: HomeSurface::here(),
            core: ScrollCore::with_offsets(
                extent,
                content,
                (scroll_x, scroll_y),
                commanded,
                Rc::new(move || crate::inherit::use_direction_at(area)),
                snap,
                place,
            ),
            _input: input,
            _relayout: relayout,
            viewport: handed,
            arrival,
            declared_arrival: signal(None),
            follows_arrival: false,
            focus: Some(focus),
            host: None,
        })
    }

    /// Makes this scroll area the control `role` itself: the box that holds focus, carries the role and scrolls are one, so a reader and the keyboard meet a single element where a control wrapped around a scroll area gave them two.
    ///
    /// For the composite widget whose items are reached by a cursor while focus stays on the widget (a tree, a listbox): its rows are no Tab stops, so a plain scroller around them would be a stop of its own only while they overflow, and a second element beside the control that holds the cursor. It is a stop whether or not its content overflows, keeps the keys [`on_key`](Self::on_key) takes, and scrolls with the rest. Call it first: the other methods of the control act on what it declares.
    ///
    /// A role that is read is followed as it changes, as a grid whose rows come to open turns into a tree of rows: it stays the same control, with the keyboard, the cursor and the place it scrolled to.
    pub fn stop(mut self, role: impl IntoReactive<focus::Role>) -> Self {
        if let Some(id) = self.focus {
            let source = role.into_source();
            let is_read = matches!(source, ReactiveSource::Reading(_));
            let role = source.keep();
            focus::host_scroller(id, untrack(|| role()));
            if is_read {
                let role = Rc::clone(&role);
                effect(move || focus::announce_as(id, role()));
            }
            focus::declare_keys(id, Rc::new(|_: &focus::Role| None));
            self.host = Some(Host {
                role,
                presented: false,
                ring: None,
                keys: None,
            });
        }
        self
    }

    /// Makes this scroll area the control `role` itself, as [`stop`](Self::stop) does, for a control that is announced and never takes focus: the list a combobox opens, whose keyboard stays on the combobox that [controls](crate::StyledContainer::controls) it and points into it. It is no Tab stop and a press does not focus it.
    pub fn presented(self, role: impl IntoReactive<focus::Role>) -> Self {
        let mut this = self.stop(role);
        if let (Some(host), Some(id)) = (&mut this.host, this.focus) {
            focus::present_scroller(id);
            host.presented = true;
        }
        this
    }

    /// Makes this [`stop`](Self::stop) a Tab stop only while `is_stop` reads true, re-read as what it reads changes: one of the panels of a control, a menu and the submenus open from it, of which only the one holding the control's keyboard is a stop. It still takes focus whenever it is given it.
    pub fn stop_while(self, is_stop: impl Fn() -> bool + 'static) -> Self {
        if let (Some(_), Some(id)) = (&self.host, self.focus) {
            focus::stop_while(id, is_stop);
        }
        self
    }

    /// The name a reader hears for this area while it is a stop of its own: while its content overflows and nothing inside it is a stop. Re-read when what `label` reads changes.
    ///
    /// Only then, because only then is the area something a reader lands on: a region that fits, or is scrolled by moving through the controls in it, is part of whatever names the box around it, and a name of its own would be said a second time on the way in. A [`stop`](Self::stop) is named the way any box is, with [`a11y_label`](crate::Accessible::a11y_label). It takes the place of an `a11y_label` on the same area.
    pub fn stop_label<W: crate::IntoWords>(self, label: impl Fn() -> W + 'static) -> Self {
        let (None, Some(id)) = (&self.host, self.focus) else {
            return self;
        };
        let (viewport, content) = (self.leaf.rect, self.core.extent);
        crate::annotation::label_follows(self.leaf.node, move || {
            viewport.get();
            content.get();
            focus::tracks_scroll_stop(id).then(&label)
        });
        self
    }

    /// The focus id this control holds focus by, or is announced by when it is [`presented`](Self::presented); `None` unless it is a [`stop`](Self::stop).
    pub fn focus_id(&self) -> Option<FocusId> {
        self.host.as_ref().and(self.focus)
    }

    /// The ring this control wears while the keyboard is what reached it, in place of the theme's, or none while `ring` answers `None`. Re-read when what `ring` reads changes.
    ///
    /// For a control whose items carry the keyboard's cursor themselves, a list, a tree or a menu: it rings the item the cursor rests on and answers `None`, and a list or a tree answers the cursor's ring while it has no item to put the cursor on, so an empty one still shows where the keyboard is.
    pub fn focus_ring(mut self, ring: impl Fn() -> Option<FocusRing> + 'static) -> Self {
        if let Some(host) = &mut self.host {
            host.ring = Some(Box::new(ring));
        }
        self
    }

    /// Declares the keys and chords this control keeps on top of those of its role, as `keys` answers for the state it is in: its [`on_key`](Self::on_key) is offered no other, and nor is its scroll, so a list that pages with Page Up and Page Down says so here. See [`StyledContainer::consumes_keys`](crate::StyledContainer::consumes_keys).
    pub fn consumes_keys<K: Into<Option<ConsumedKeys>>>(
        self,
        keys: impl Fn() -> K + 'static,
    ) -> Self {
        if let (Some(_), Some(id)) = (&self.host, self.focus) {
            focus::declare_keys(
                id,
                Rc::new(move |role: &focus::Role| {
                    let kept = keys().into().unwrap_or(ConsumedKeys::EMPTY);
                    Some(role.consumed_keys() | kept)
                }),
            );
        }
        self
    }

    /// Fire `f(&key)` for keys pressed while this control holds focus; a key it answers `true` for does not also scroll. See [`StyledContainer::on_key`](crate::StyledContainer::on_key).
    pub fn on_key<A: crate::KeyAnswer>(self, keys: impl Fn(&Key) -> A + 'static) -> Self {
        self.maybe_on_key(Some(keys))
    }

    /// [`on_key`](Self::on_key) for a handler the caller may not have supplied.
    pub fn maybe_on_key<A: crate::KeyAnswer>(
        mut self,
        keys: Option<impl Fn(&Key) -> A + 'static>,
    ) -> Self {
        if let (Some(host), Some(keys)) = (&mut self.host, keys) {
            host.keys = Some(Box::new(move |key| keys(key).took()));
        }
        self
    }

    /// Fire `f(true)`/`f(false)` when this control gains/loses keyboard focus. See [`StyledContainer::on_focus`](crate::StyledContainer::on_focus).
    pub fn on_focus(self, f: impl Fn(bool) + 'static) -> Self {
        let (Some(_), Some(id)) = (&self.host, self.focus) else {
            return self;
        };
        let last = Rc::new(std::cell::Cell::new(focus::is_focused(id)));
        effect(move || {
            let now = focus::is_focused(id);
            if now != last.get() {
                last.set(now);
                f(now);
            }
        });
        self
    }

    /// [`on_focus`](Self::on_focus) for a handler the caller may not have supplied.
    pub fn maybe_on_focus(self, f: Option<crate::Handler<fn(bool)>>) -> Self {
        match f {
            Some(f) => {
                let f = f.keep();
                self.on_focus(move |focused| f.run(focused))
            }
            None => self,
        }
    }

    /// Declares which control inside this one the cursor rests on while focus stays here. See [`StyledContainer::active_descendant`](crate::StyledContainer::active_descendant).
    pub fn active_descendant(self, read: impl Fn() -> Option<FocusId> + 'static) -> Self {
        if let (Some(_), Some(id)) = (&self.host, self.focus) {
            focus::set_active_descendant(id, read);
        }
        self
    }

    /// Declares that this control, a list box, a grid or a tree, lets more than one of its items be chosen at once. See [`StyledContainer::multiselectable`](crate::StyledContainer::multiselectable).
    pub fn multiselectable(self) -> Self {
        if let (Some(_), Some(id)) = (&self.host, self.focus) {
            focus::set_multiselectable(id);
        }
        self
    }

    /// Pulls the scroll offset back inside the content, for after the content or the viewport changed size.
    pub fn clamp_scroll(&mut self) {
        self.core.clamp_scroll(self.leaf.rect.get());
    }

    /// Resets the scroll offset to where the content starts, at the top and on the side the text starts from, e.g. when swapping the content shown in the viewport.
    pub fn scroll_to_top(&mut self) {
        self.core.scroll_to_top(self.leaf.rect.peek());
    }

    /// The area's rect as layout last placed it, in logical pixels.
    pub fn viewport_rect(&self) -> Rect {
        self.leaf.rect.get()
    }

    /// Declares how far short of each edge of its view this scroll stops what it brings into view: the strip a bar drawn over it covers, so an anchor arrived at, a selection followed or a focused control is not left under the bar. Re-read when what `margin` reads changes. See [`ScrollViewport::arrival_margin`].
    pub fn arrival_margin(mut self, margin: impl Fn() -> Insets + 'static) -> Self {
        self.declare_arrival_margin(margin);
        self
    }

    pub(crate) fn declare_arrival_margin(&mut self, margin: impl Fn() -> Insets + 'static) {
        self.declared_arrival.set(Some(Rc::new(margin)));
        self.follow_arrival_margin(Insets::default);
    }

    /// Keeps the arrival margin at the declared one, or at what `fallback` answers while none is declared. The first fallback a scroll is given is the one it keeps.
    pub(crate) fn follow_arrival_margin(&mut self, fallback: impl Fn() -> Insets + 'static) {
        if std::mem::replace(&mut self.follows_arrival, true) {
            return;
        }
        let (arrival, declared) = (self.arrival, self.declared_arrival);
        let (node, laid_out) = (self.leaf.node, self.leaf.rect);
        effect(move || {
            let margin = declared.get().map_or_else(&fallback, |rule| {
                // The box above that says a direction is known only once this one hangs from it, which its layout tells.
                laid_out.get();
                crate::painting::painting(node, || rule())
            });
            if arrival.peek() != margin {
                arrival.set(margin);
            }
        });
    }

    /// Keeps the vertical bar's width beside the content while there is more of it than shows, laying the content out that much narrower, and keeps the bar up for as long: for rows whose far edge says something a floating bar would cover. Off by default, so the bar floats over the content and fades at rest.
    pub fn reserve_bar(self) -> Self {
        self.core.bars.stay_up();
        let (host, viewport, content) = (self.leaf.node, self.leaf.rect, self.core.extent);
        let reserved = Cell::new(0.0f32);
        effect(move || {
            let (_, down) = overflow_axes(viewport.get(), content.get());
            let gutter = if down {
                ScrollbarStyle::default().width
            } else {
                0.0
            };
            if reserved.replace(gutter) != gutter {
                layout_reactive::set_scroll_gutter(host, gutter);
            }
        });
        self
    }

    /// Moves the content sideways for a vertical turn of the wheel while it has nowhere to go vertically: a strip of tabs or chips, which a mouse with one wheel could otherwise only move by its arrows. Turning the wheel toward the reader goes on toward the end of the line, leftward right to left. Off by default, so a block that only scrolls sideways lets the page around it take the wheel. The same on every target: a document, which moves such a block by a vertical wheel only with Shift held, has the turn moved sideways for it.
    pub fn wheel_scrolls_sideways(mut self) -> Self {
        self.core.wheel_scrolls_sideways = true;
        self
    }

    /// Lets a mouse move the content by dragging it, as a finger does: once a press on the content has moved past the drag threshold, the content follows the pointer, the press is no longer what it landed on, and letting go carries the content on and comes to rest at a snap point as a lifted finger does. Escape, another button or the window losing focus while it is held puts the content back where the press found it. A press that something inside drags itself, a slider or a row being reordered, stays that one's. For a carousel or a gallery, whose items a mouse is expected to slide. Off by default, so a press dragged across the content selects text or does nothing. The same on every target: where a document scrolls the box, the content is moved by asking it for each offset, and once let go the document glides it to where it comes to rest over its own smooth scroll, its snapping held off meanwhile.
    pub fn drag_scrolls(mut self) -> Self {
        self.core.drag_scrolls = true;
        self
    }

    /// Draws no bars over the view, for a scroll moved by controls of its own: a carousel's slides, moved by its Previous, Next and dots and by dragging them. A press where a bar would stand reaches the content, and the wheel, the keys and a finger still scroll it.
    pub fn bars_hidden(mut self) -> Self {
        self.core.bars_hidden = true;
        self
    }

    /// Fades the content toward each edge of the view past which there is more of it, so a row or a column that runs on shows that it does: from unseen at the edge to whole the theme's `scroll_fade` in, and no deeper than the content still runs past that edge, so a fade grows as the view leaves an end and is gone once it reaches one. The edges follow the reading direction, as the content does: right to left a row opens at its right end with only its left edge faded. Nothing fades while the content fits, and the bars and the keyboard's ring stay whole over it. Off by default.
    pub fn fade_edges(mut self) -> Self {
        self.core.fades = true;
        self
    }

    /// Makes the view follow the end of its content down the view while it is at it, for a log, a terminal, a feed or a conversation: content that grows, or a view that shrinks, leaves the end in view. Anything that moves the view away from the end lets go, whether the reader moved it (the wheel, a finger, the scroll keys, the bar, a selection dragged past the edge) or the app did ([`ScrollViewport::scroll_to`], a reveal); reaching the end again, or [`ScrollViewport::scroll_to_end`], takes it up again. While a hand is on the view, a press held on it or on its bar, the view stays where the reader holds it, and catches up once let go at the end. Whether it is following is [`ScrollViewport::following`], or bound with [`following`](Self::following).
    ///
    /// While `follows` reads false the view stays where it is, as one that never followed.
    pub fn follow_end(self, follows: impl Fn() -> bool + 'static) -> Self {
        let viewport = self.viewport.clone();
        let offset = self.core.scroll_y;
        effect(move || {
            let (follows, y) = (follows(), offset.get());
            reactive_core::untrack(|| {
                viewport.place().set_follows(follows);
                if viewport.place().opened()
                    && let Some((_, down)) = viewport.placed_travels()
                {
                    viewport.place().settle_following(down, y);
                }
            });
        });
        self
    }

    /// Binds whether the view follows its end to `following`: written as it takes it up and lets it go, and the view taken to the end when `true` is written there, or let go where it is when `false` is. See [`follow_end`](Self::follow_end).
    pub fn following(self, following: impl Into<reactive_core::Binding<bool>>) -> Self {
        let following = following.into();
        let held = self.viewport.place().following();
        let asked = following;
        let viewport = self.viewport.clone();
        effect(move || {
            let wanted = asked.get();
            reactive_core::untrack(|| {
                if wanted == held.peek() {
                    return;
                }
                match wanted {
                    true => {
                        viewport.scroll_to_end();
                        held.set(viewport.place().follows());
                    }
                    false => held.set(false),
                }
            });
        });
        effect(move || {
            let now = held.get();
            reactive_core::untrack(|| following.set_if_changed(now));
        });
        self
    }

    /// Where the view opens, the first time its content is laid out: at the start, at the end, or with the place a `page_anchor:` names at its top. A scroll reopened at a place it [kept](Self::new_kept) opens where the reader left it instead. See [`OpenAt`](crate::OpenAt).
    pub fn open_at(self, at: crate::OpenAt) -> Self {
        self.viewport.place().open_at(at);
        self
    }

    /// Keeps `shown` at the anchors whose boxes show in the view, in the order a reader comes to them. See [`ScrollViewport::page_anchors_in_view`].
    pub fn track_page_anchors(self, shown: RwSignal<Vec<Arc<str>>>) -> Self {
        let viewport = self.viewport.clone();
        effect(move || {
            let now = viewport.page_anchors_in_view();
            reactive_core::untrack(|| shown.set_if_changed(now));
        });
        self
    }

    /// Makes the view come to rest at snap points along `snap.axis`: one for each item of its content, the boxes it holds directly, or for the first of each run of them [`snap_every`](Self::snap_every) asks for, an item with no length along the axis being no place to rest, with each one's `snap.align` part at that part of the view the [`arrival_margin`](Self::arrival_margin) leaves, never past either end of the content. Off by default, so the view rests wherever a gesture leaves it.
    ///
    /// A finger, a touchpad or a dragged bar let go of, and a wheel once it stops, take it to the point it lands on as a panel swiped toward its edge does: thrown as fast as the theme's `motion_swipe_speed`, on to the next point the way it went, or as far as its speed carries under [`SnapFling::Several`](crate::SnapFling::Several); slower, to the nearest. A notch of the wheel and a key that scrolls go to the next point the way they move. It gets there over the theme's `motion_long`, at once under reduced motion. Under [`SnapRest::Near`](crate::SnapRest::Near) it comes to rest at a point only when it would stop near one. An item longer than the view lets it rest anywhere it fills the view. A change of layout leaves a view resting at a point at that point. A document scrolls the content itself and comes to rest at the same points.
    pub fn snap(self, snap: crate::Snap) -> Self {
        let state = Rc::clone(&self.core.snap);
        state.declare(snap);
        let content_node = self.core.content.borrow().layout_node();
        let laid_out = Rc::clone(&state);
        effect(move || {
            let Some((snap, viewport, content, margin, direction)) = laid_out.layout() else {
                return;
            };
            let items: Vec<(NodeId, Rect)> = layout_reactive::use_children(content_node)
                .into_iter()
                .filter(|node| !layout_reactive::use_display_none(*node))
                .step_by(laid_out.every.get().get())
                .filter_map(|node| Some((node, layout_signal(node)?.get())))
                .filter(|(_, rect)| match snap.axis {
                    crate::Axis::Horizontal => rect.width > 0.0,
                    crate::Axis::Vertical => rect.height > 0.0,
                })
                .collect();
            let points = crate::scroll_snap::Points::work_out(
                snap, viewport, content, &items, margin, direction,
            );
            reactive_core::untrack(|| laid_out.relayout(points));
        });
        let offset = match snap.axis {
            crate::Axis::Horizontal => self.core.scroll_x,
            crate::Axis::Vertical => self.core.scroll_y,
        };
        effect(move || {
            offset.get();
            reactive_core::untrack(|| state.follow());
        });
        self
    }

    /// Binds the snap point the view rests at, counted from the first, to `at`: written as the view comes to rest at one, and the view taken to the one written there, as [`ScrollViewport::snap_to`] does. See [`snap`](Self::snap).
    pub fn snapped(self, at: impl Into<reactive_core::Binding<usize>>) -> Self {
        let at = at.into();
        let state = Rc::clone(&self.core.snap);
        let asked = at;
        let followed = Rc::clone(&state);
        effect(move || {
            let index = asked.get();
            reactive_core::untrack(|| {
                if index != followed.index_signal().peek() {
                    followed.go_to(index, true);
                }
            });
        });
        let index = state.index_signal();
        effect(move || {
            let now = index.get();
            reactive_core::untrack(|| at.set_if_changed(now));
        });
        self
    }

    /// Puts a snap point at the first item and at every `count` items after it, in the order they are written, in place of one at each, the items between coming to rest with the first of their run: a row moved a page at a time. Re-read when what `count` reads changes, so a page that shows fewer items on a narrow surface moves fewer at a time. Panics on a count of none. See [`snap`](Self::snap).
    pub fn snap_every(self, count: impl Fn() -> usize + 'static) -> Self {
        let every = self.core.snap.every;
        effect(move || {
            let count = std::num::NonZeroUsize::new(count())
                .expect("a scroll that snaps comes to rest at one item in every one or more");
            reactive_core::untrack(|| every.set_if_changed(count));
        });
        self
    }

    /// Keeps `count` at how many snap points the view has. See [`ScrollViewport::snap_count`].
    pub fn track_snap_count(self, count: RwSignal<usize>) -> Self {
        let state = Rc::clone(&self.core.snap);
        effect(move || {
            let now = state.count();
            reactive_core::untrack(|| count.set_if_changed(now));
        });
        self
    }

    /// Makes this the surface's primary scroll: the one that stands for the whole page. [`ScrollPage`](crate::ScrollPage) is the way in; a document maps this scroll onto its own and shows its own bar for it, and every other target is unchanged.
    pub(crate) fn into_primary(mut self) -> Self {
        self.core.primary = true;
        if let Some(id) = self.focus.take() {
            focus::unregister(id);
        }
        self
    }

    /// Whether a primary press inside this area, which its content answered with `result`, gives it focus. A control takes it unless it is only presented or its content took the press; a plain area takes it while it is a stop of its own, whatever inside it was pressed, as a browser focuses a scroller it made focusable.
    fn pressed_into_focus(&self, id: FocusId, result: &EventResult) -> bool {
        match &self.host {
            Some(host) => !host.presented && *result != EventResult::Handled,
            None => focus::is_scroll_stop(id),
        }
    }

    /// Where a key held by this scroll moves its content, clamped to how far the content goes; `None` for a key that does not scroll, scrolls an axis the content fits along, or is held with Ctrl, Alt or Meta, which leave it to the host and the app's shortcuts as the area leaves it to them on every target, or with Shift, which stretches a selection but where it turns Space back.
    fn keyed_offset(&self, press: &KeyPress) -> Option<(f32, f32)> {
        let KeyPress { key, modifiers, .. } = press;
        let stretches_a_selection = modifiers.is_shift && *key != Key::Named(NamedKey::Space);
        let viewport = self.leaf.rect.peek();
        let content = self.core.extent.peek();
        if stretches_a_selection
            || !platform_core::consumes(
                scrolling_keys(viewport, content),
                press,
                platform_core::keyboard_convention(),
            )
        {
            return None;
        }
        let (x, y) = (self.core.scroll_x.peek(), self.core.scroll_y.peek());
        let (_, line) = ScrollDelta::Lines { x: 0.0, y: 1.0 }.pixels();
        let page = (viewport.height - line).max(line);
        let (across, down) = self.core.travels(viewport, content);
        let (to_x, to_y) = match key {
            Key::Named(NamedKey::ArrowDown) => (x, y + line),
            Key::Named(NamedKey::ArrowUp) => (x, y - line),
            Key::Named(NamedKey::ArrowRight) => (x + line, y),
            Key::Named(NamedKey::ArrowLeft) => (x - line, y),
            Key::Named(NamedKey::PageDown) => (x, y + page),
            Key::Named(NamedKey::PageUp) => (x, y - page),
            Key::Named(NamedKey::Space) if modifiers.is_shift => (x, y - page),
            Key::Named(NamedKey::Space) => (x, y + page),
            Key::Named(NamedKey::Home) => (x, down.start()),
            Key::Named(NamedKey::End) => (x, down.end()),
            _ => return None,
        };
        let (to_x, to_y) = (across.clamp(to_x), down.clamp(to_y));
        let snap = &self.core.snap;
        Some(match snap.gestures_on() {
            Some(crate::Axis::Horizontal) => (snap.toward(x, to_x), to_y),
            Some(crate::Axis::Vertical) => (to_x, snap.toward(y, to_y)),
            None => (to_x, to_y),
        })
    }

    /// All that the area scrolls, where a document left to itself would stop short of its end.
    fn reach(&self) -> Option<Rect> {
        let extent = self.core.extent.get();
        let content = self.core.content.borrow().layout_node();
        layout_reactive::runs_past_its_box(content).then_some(extent)
    }

    #[cfg(test)]
    pub(crate) fn content_node(&self) -> NodeId {
        self.core.content.borrow().layout_node()
    }
}

impl_leaf_widget!(LayoutScrollArea);

impl Component for LayoutScrollArea {
    fn view(&self) -> RenderNode {
        let rect = self.leaf.rect.get();
        let ring = self
            .focus
            .filter(|id| focus::is_focus_visible(*id))
            .and_then(
                |id| match self.host.as_ref().and_then(|host| host.ring.as_ref()) {
                    Some(ring) => ring(),
                    None => Some(ring_of(id)),
                },
            );
        let ring_offset = use_theme_tokens().focus_ring_offset();
        // Its own box rather than `LayoutLeaf::at_layout_position`: the content is placed by the scroll offset, not by the leaf's placement, so the two must not both apply.
        let (content, fade) = self
            .core
            .drawn(rect, ring.map(|ring| ring.reach(ring_offset)));
        let role = self
            .host
            .as_ref()
            .map_or(renderer_core::Role::ScrollArea, |host| (host.role)());
        let element = crate::element::for_target(self.leaf.node, role.clone(), || {
            let mut semantics = renderer_core::Semantics::of(role);
            match (&self.host, self.focus) {
                (Some(_), Some(id)) => focus::describe(id, &mut semantics),
                (None, Some(id)) if focus::tracks_scroll_stop(id) => {
                    focus::describe(id, &mut semantics);
                }
                _ => {}
            }
            crate::element::with_semantics_scrolled(self.leaf.node, semantics, |element| {
                element
                    .asking_to_scroll(self.core.pending_command())
                    .as_primary_scroll(self.core.primary)
                    .arriving_within(self.arrival.get())
                    .reaching(self.reach())
                    .snapping(self.core.snap.described())
                    .fading(fade)
                    .dragged_by_mouse(self.core.drag_scrolls)
                    .sideways_by_wheel(self.core.wheel_scrolls_sideways)
            })
        });
        let within = self
            .core
            .standing_still(crate::element::painted_within(rect));
        let ring = ring
            .into_iter()
            .flat_map(|ring| ring.nodes(rect, within, BorderRadius::zero(), ring_offset));
        crate::element::holding(element, std::iter::once(content).chain(ring))
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // The surface already performed the scroll, so what needs correcting is this widget's idea of where the content is.
        if let Event::BoxScrolled { box_id, x, y } = event
            && *box_id == renderer_core::ElementId(self.leaf.node.into())
        {
            self.core.follow(*x, *y);
            return EventResult::Handled;
        }
        if let Event::KeyPressed(press) = event
            && let Some(id) = self.focus.filter(|id| focus::is_key_target(*id))
            && focus::offers(id, press)
        {
            if let Some(keys) = self.host.as_ref().and_then(|host| host.keys.as_ref())
                && crate::input_region::receives_input(self.leaf.node)
                && keys(&press.key)
            {
                return EventResult::Handled;
            }
            if let Some((x, y)) = self.keyed_offset(press) {
                self.core.command(x, y);
                return EventResult::Handled;
            }
        }
        let result = self.core.on_event(event, self.leaf.rect.get());
        if let Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            ..
        } = event
            && let Some(id) = self.focus
            && self.leaf.rect.peek().contains(*x as f32, *y as f32)
            && self.pressed_into_focus(id, &result)
        {
            focus::request_from_pointer(id);
        }
        result
    }

    fn debug_name(&self) -> &'static str {
        "ScrollArea"
    }
}

impl Drop for LayoutScrollArea {
    fn drop(&mut self) {
        self.host.take();
        if let Some(id) = self.focus {
            self.home.with_entered(|| focus::unregister(id));
        }
    }
}

/// Whether content of `content`'s size can scroll in a laid-out `viewport`, past the rounding a layout leaves between two boxes meant to be equal.
fn overflows(viewport: Rect, content: Rect) -> bool {
    let (across, down) = overflow_axes(viewport, content);
    across || down
}

/// Along which axes, across and down, content of `content`'s size can scroll in a laid-out `viewport`.
fn overflow_axes(viewport: Rect, content: Rect) -> (bool, bool) {
    if viewport.width <= 0.0 || viewport.height <= 0.0 {
        return (false, false);
    }
    (
        scroll_range(viewport.width, content.width) > 0.0,
        scroll_range(viewport.height, content.height) > 0.0,
    )
}

/// How far content `content` long can scroll in a viewport `viewport` long: nowhere within the pixel a laid-out viewport can lose to its content, since both of its edges are snapped to whole pixels and the content's length is not.
fn scroll_range(viewport: f32, content: f32) -> f32 {
    const SLACK: f32 = 1.0;
    match content - viewport {
        excess if excess > SLACK => excess,
        _ => 0.0,
    }
}

/// The keys that scroll content of `content`'s size in `viewport`: the arrows along each axis it overflows, and paging, Home, End and Space while it overflows downwards, as a page scrolls.
fn scrolling_keys(viewport: Rect, content: Rect) -> ConsumedKeys {
    let (across, down) = overflow_axes(viewport, content);
    let mut keys = ConsumedKeys::EMPTY;
    if across {
        keys = keys | ConsumedKeys::HORIZONTAL_ARROWS;
    }
    if down {
        keys = keys
            | ConsumedKeys::VERTICAL_ARROWS
            | ConsumedKeys::PAGING
            | ConsumedKeys::EDGES
            | ConsumedKeys::SPACE;
    }
    keys
}

#[cfg(test)]
impl ScrollCore {
    fn bars_up(&self) {
        self.bars.wake();
        motion_core::tick();
        reactive_core::advance_clock(BARS_FADE * 2);
        motion_core::tick();
    }
}

#[cfg(test)]
#[path = "scroll_area.test.rs"]
mod tests;

#[cfg(test)]
#[path = "scroll_area.scrollbar.test.rs"]
mod scrollbar_tests;

#[cfg(test)]
#[path = "scroll_area.touchpad.test.rs"]
mod touchpad_tests;

/// The bar on a surface that holds the content itself — a document backend, where the compositor scrolls and this widget is told where the content ended up rather than deciding it.
#[cfg(test)]
#[path = "scroll_area.surface_scroll.test.rs"]
mod surface_scroll_tests;

#[cfg(test)]
#[path = "scroll_area.sticky.test.rs"]
mod sticky_tests;

#[cfg(test)]
#[path = "scroll_area.padding.test.rs"]
mod padding_tests;

#[cfg(test)]
#[path = "scroll_area.intrinsic.test.rs"]
mod intrinsic_tests;

#[cfg(test)]
#[path = "scroll_area.control.test.rs"]
mod control_tests;

#[cfg(test)]
#[path = "scroll_area.stop.test.rs"]
mod stop_tests;

#[cfg(test)]
#[path = "scroll_area.direction.test.rs"]
mod direction_tests;

#[cfg(test)]
#[path = "scroll_area.snap.test.rs"]
mod snap_tests;

#[cfg(test)]
#[path = "scroll_area.fade.test.rs"]
mod fade_tests;

#[cfg(test)]
#[path = "scroll_area.place.test.rs"]
mod place_tests;

#[cfg(test)]
#[path = "scroll_area.mouse_drag.test.rs"]
mod mouse_drag_tests;

#[cfg(test)]
#[path = "scroll_area.gesture_end.test.rs"]
mod gesture_end_tests;
