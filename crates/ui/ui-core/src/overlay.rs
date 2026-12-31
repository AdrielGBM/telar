//! [`Overlay`]: a top layer — content laid out out-of-flow, hoisted to the top at compose time, and hit-tested ahead of the tree.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geometry_core::{Align, Rect, Size};
use i18n_core::Direction;
use layout_core::{LayoutError, LayoutStyle, NodeId, Rooms};
use platform_core::Event;
use reactive_core::{Reactive, ReadSignal, RwSignal};
use ui_tree::{
    Component, EventResult, OverlaySink, RenderNode, register_overlay, unregister_overlay,
};

use crate::context::layout_signal;
use crate::dismiss::{CloseCause, CloseRequest, DismissRegistration, Heard};
use crate::drag::{HeldStroke, HoldStroke, StrokeEvent};
use crate::focus::Walked;
use crate::handler::KeptHandler;
use crate::inherit::use_direction_at;
use crate::input_region::{
    Answering, InputHandle, peek_hidden, receives_input, use_hidden, visible_rect, withhold,
};
use crate::layout_item::{LayoutItem, TrackedChildren, register_container};
use crate::pointer::dispatch_container_event;
use crate::pointer_trace;
use crate::presence::Departure;
use crate::press_away::{AwayPress, PressAway};
use crate::surface::ScaffoldPlace;
use crate::surface_context::HomeSurface;

/// Which side of the thing it belongs to a panel opens on, written the way the line reads: [`Start`](Self::Start) and [`End`](Self::End) are the left and the right in a left-to-right surface and the other way round in a right-to-left one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Above it — a menu opening upward.
    Above,
    /// Below it — a menu dropping down from its button.
    Below,
    /// Beside it on its leading side — where a tooltip goes when the trigger sits in a vertical rail and the room is sideways.
    Start,
    /// Beside it on its trailing side.
    End,
}

impl Side {
    /// Whether the side lies past the thing along its axis, below it or to its right, in a surface written `direction`.
    fn after(self, direction: Direction) -> bool {
        match self {
            Self::Below => true,
            Self::Above => false,
            Self::End => direction == Direction::Ltr,
            Self::Start => direction == Direction::Rtl,
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Above | Self::Below)
    }

    /// The side across the thing from this one: above for below, the end for the start.
    pub fn opposite(self) -> Self {
        match self {
            Self::Above => Self::Below,
            Self::Below => Self::Above,
            Self::Start => Self::End,
            Self::End => Self::Start,
        }
    }

    /// The edge this side is in a box written `direction`: its start is the left one left to right and the right one right to left.
    pub fn edge(self, direction: Direction) -> ScaffoldPlace {
        match self {
            Self::Above => ScaffoldPlace::Top,
            Self::Below => ScaffoldPlace::Bottom,
            Self::Start | Self::End if self.after(direction) => ScaffoldPlace::Right,
            Self::Start | Self::End => ScaffoldPlace::Left,
        }
    }
}

/// The world-vs-local anchor fallback shared by the anchored menu/select/tooltip panels.
///
/// Uses the trigger's *on-screen* rect, not its laid-out one: a trigger inside a scrolled viewport is drawn somewhere other than where it was laid out, and a panel placed at the laid-out spot lands off by the scroll offset.
pub fn anchor_rect(node: NodeId, fallback: &ReadSignal<Rect>) -> Rect {
    visible_rect(node).unwrap_or_else(|| fallback.peek())
}

/// Where `node` is drawn now, read reactively so whatever is placed by it follows it; `None` while it is not laid out.
fn laid_out(node: NodeId) -> Option<Rect> {
    let laid = layout_signal(node)?;
    laid.get();
    Some(anchor_rect(node, &laid))
}

/// Gap kept between an anchored panel and the edge it was pushed off where nothing says another, so a shifted bubble does not sit flush against the window.
const EDGE_MARGIN: f32 = 4.0;

/// The area an anchored panel has to stay inside: the part of the surface the system leaves to the app, whatever box its root is, read reactively so a panel follows a resize and the system's bars as they come and go.
fn overlay_viewport() -> Rect {
    let size = crate::context::use_surface_size();
    let kept = crate::context::use_safe_area_insets();
    Rect::new(
        kept.left,
        kept.top,
        (size.width - kept.left - kept.right).max(0.0),
        (size.height - kept.top - kept.bottom).max(0.0),
    )
}

/// How a panel is set beside the thing it belongs to and kept inside the area it may occupy: one rule for every anchored panel, whether a transform moves it there (a tooltip) or it is sized to the room it has (a dropdown's list, a context menu and its submenus).
///
/// A panel is placed from its anchor and then kept on screen. It **flips** to the other side when the asked-for one is too small for it and the other has more room, it **turns** to another axis, one [`or`](Self::or) names, where neither of those sides holds it, it is **capped** to the room on the side it ends up on — which is what makes a long list scroll instead of running off the surface — and it **shifts** along the anchor's edge when it overflows across it. Without the second half a tooltip on the rightmost button of a toolbar runs past the window, which is not a rare case but the common one. An anchor standing at the area's edge or past it, under a bar the system keeps there, say, **holds** the panel off that edge, inside the area. The anchor is never covered: a flip moves the panel to its other side, a hold only moves it further away, and a shift only slides along the edge it is already on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchoring {
    /// What the panel opens beside, as drawn: a trigger's on-screen rect, or a rect of no size at the point a context menu was asked for.
    pub anchor: Rect,
    /// Which side of the anchor the panel opens on.
    pub side: Side,
    /// A side on the other axis, which the panel turns to where neither the side asked for nor the one across the anchor holds it; `None` for a panel that stays on its axis.
    pub or: Option<Side>,
    /// How the panel lines up along the side it opens on, whichever axis that is; `None` as that side reads: a panel above or below its anchor starts where the anchor starts, one beside it is centered on it.
    pub align: Option<Align>,
    /// Between the anchor and the panel.
    pub gap: f32,
    /// Between the panel and the edges of the area it stays inside: how close to one it is pushed.
    pub edge_margin: f32,
    /// The area the panel has to stay inside: for an [`Anchored`] panel, the part of the surface it is drawn on that the system leaves to the app.
    pub viewport: Rect,
    /// The way the surface reads, which [`Side::Start`], [`Side::End`], [`Align::Start`] and [`Align::End`] are resolved against.
    pub direction: Direction,
}

impl Anchoring {
    /// No gap, 4 logical pixels kept to the edges, no turn to another axis, and the alignment `side` reads as.
    pub fn new(anchor: Rect, side: Side, viewport: Rect, direction: Direction) -> Self {
        Self {
            anchor,
            side,
            or: None,
            align: None,
            gap: 0.0,
            edge_margin: EDGE_MARGIN,
            viewport,
            direction,
        }
    }

    /// The anchoring with `gap` logical pixels between the anchor and the panel.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// The anchoring with the panel aligned to `align`.
    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    /// The anchoring with the panel turned to `side`, on the other axis, where neither the side asked for nor the one across the anchor holds it, and to the one across from `side` where that holds it and `side` does not. A panel that fits nowhere goes where the most of it shows. A side on the axis the panel already opens along changes nothing, both of that axis's sides being tried first.
    pub fn or(mut self, side: Side) -> Self {
        self.or = Some(side);
        self
    }

    /// The anchoring with the panel kept `margin` logical pixels from the edges of its area.
    pub fn edge_margin(mut self, margin: f32) -> Self {
        self.edge_margin = margin;
        self
    }

    /// The largest panel [`place`](Self::place) sets down without leaving the viewport on the axis asked for: the roomier side of the anchor along its side, the whole viewport across it. [`rooms`](Self::rooms) is this and that of the axis it may turn to.
    ///
    /// What a panel is capped to *before* it is laid out, so it can be sized by its content and placed after. The roomier side and not the side it opens on, because that side is not known until its size is — and it does not have to be: a panel that fits where it was asked to open is no bigger than the room there, and one that does not opens on the roomier side, which is this.
    pub fn room(&self) -> Size {
        let (after, before) = self.lengths();
        let along = after.max(before);
        match self.side.vertical() {
            true => Size::new(self.across(self.viewport.width), along),
            false => Size::new(along, self.across(self.viewport.height)),
        }
    }

    /// The largest panels [`place`](Self::place) sets down without leaving the viewport: [`room`](Self::room), and the same on the axis the panel may turn to.
    pub fn rooms(&self) -> Rooms {
        let asked = Rooms::from(self.room());
        match self.turned() {
            Some(turned) => asked.or(turned.room()),
            None => asked,
        }
    }

    /// The same anchoring on the axis the panel may turn to.
    fn turned(&self) -> Option<Self> {
        let side = self.or.filter(|or| or.vertical() != self.side.vertical())?;
        Some(Self {
            side,
            or: None,
            ..*self
        })
    }

    /// The anchoring on the axis a panel of `size` opens along.
    fn on_its_axis(&self, size: Size) -> Self {
        self.turned()
            .filter(|_| self.rooms().other_for(size).is_some())
            .unwrap_or(*self)
    }

    /// Whether a panel `along` long opens past the anchor's far edge, and how long it may be there.
    fn opens(&self, along: f32) -> (bool, f32) {
        let (after, before) = self.lengths();
        let asked_after = self.side.after(self.direction);
        let (asked, other) = match asked_after {
            true => (after, before),
            false => (before, after),
        };
        let stays = along <= asked || asked >= other;
        match asked_after == stays {
            true => (true, after),
            false => (false, before),
        }
    }

    /// The side a panel of `size` opens on, which is the one asked for wherever it holds the panel.
    pub fn taken(&self, size: Size) -> Side {
        let set = self.on_its_axis(size);
        let along = match set.side.vertical() {
            true => size.height,
            false => size.width,
        };
        match set.opens(along).0 == set.side.after(set.direction) {
            true => set.side,
            false => set.side.opposite(),
        }
    }

    /// Where a panel of `size` goes and how big it may be there: the rect to draw it in, on whole pixels.
    pub fn place(&self, size: Size) -> Rect {
        self.on_its_axis(size).set_down(size)
    }

    fn set_down(&self, size: Size) -> Rect {
        let vertical = self.side.vertical();
        let (along, across_size) = match vertical {
            true => (size.height, size.width),
            false => (size.width, size.height),
        };
        let (opens_after, longest) = self.opens(along);
        let along = along.min(longest);

        let (a, v) = (self.anchor, self.viewport);
        let (from, to) = self.bounds();
        let main = match opens_after {
            true => from,
            false => to - along,
        };
        let (a_cross, a_cross_extent, v_cross, v_cross_extent) = match vertical {
            true => (a.x, a.width, v.x, v.width),
            false => (a.y, a.height, v.y, v.height),
        };
        let across_size = across_size.min(self.across(v_cross_extent));
        let leads_from_right = vertical && self.direction == Direction::Rtl;
        let align = self.align.unwrap_or(match vertical {
            true => Align::Start,
            false => Align::Center,
        });
        let cross = match (align, leads_from_right) {
            (Align::Start, false) => a_cross,
            (Align::Start, true) => a_cross + a_cross_extent - across_size,
            (Align::Center, _) => a_cross + (a_cross_extent - across_size) / 2.0,
            (Align::End, false) => a_cross + a_cross_extent - across_size,
            (Align::End, true) => a_cross,
        };
        // Slid along the edge rather than clamped blindly, so a panel wider than the viewport keeps its leading edge — where its content starts — visible: the clamp applied last wins.
        let (lowest, highest) = (
            v_cross + self.edge_margin,
            v_cross + v_cross_extent - self.edge_margin - across_size,
        );
        let cross = match leads_from_right {
            false => cross.min(highest).max(lowest),
            true => cross.max(lowest).min(highest),
        };
        // A centered panel lands on a half pixel whenever the two differ by an odd size, and a surface at a half pixel has soft edges and softer text.
        let (main, cross) = (main.round(), cross.round());
        match vertical {
            true => Rect::new(cross, main, across_size, along),
            false => Rect::new(main, cross, along, across_size),
        }
    }

    /// The room past the anchor's far edge along its side's axis (below it, or to its right) and before its near edge, each short of the gap and the edge margin.
    fn lengths(&self) -> (f32, f32) {
        let (v_start, v_end) = self.extent();
        let (from, to) = self.bounds();
        let after = v_end - self.edge_margin - from;
        let before = to - (v_start + self.edge_margin);
        (after.max(0.0), before.max(0.0))
    }

    /// Where a panel past the anchor starts along its side's axis, and where one before it ends: the gap away from the anchor, and held the edge margin inside the viewport where the anchor stands at its edge or past it, which only ever moves the panel further from the anchor.
    fn bounds(&self) -> (f32, f32) {
        let a = self.anchor;
        let (a_start, a_end) = match self.side.vertical() {
            true => (a.y, a.y + a.height),
            false => (a.x, a.x + a.width),
        };
        let (v_start, v_end) = self.extent();
        (
            (a_end + self.gap).max(v_start + self.edge_margin),
            (a_start - self.gap).min(v_end - self.edge_margin),
        )
    }

    /// What a viewport `extent` across leaves a panel once the edge margin is kept on both sides.
    fn across(&self, extent: f32) -> f32 {
        (extent - self.edge_margin * 2.0).max(0.0)
    }

    /// Where the viewport starts and ends along the side's axis.
    fn extent(&self) -> (f32, f32) {
        let v = self.viewport;
        match self.side.vertical() {
            true => (v.y, v.y + v.height),
            false => (v.x, v.x + v.width),
        }
    }
}

/// What a panel is set beside, or kept inside: a box, followed wherever it is drawn, or a rect read as it stands, a point being one of no size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnchorTarget {
    /// A box, followed wherever it is drawn.
    Node(NodeId),
    /// A rect, read as it stands.
    Rect(Rect),
}

/// What a panel may be set beside, or kept inside: a box or a rect, one held in an `Option`, in a reading or in a signal, as the one a box writes its node into (`track_node_id:`), which sets the panel nowhere, and keeps it inside nothing more than the surface, while it holds none.
pub trait IntoAnchorTarget {
    /// The box or the rect, or `None` while there is none.
    fn anchor_target(&self) -> Option<AnchorTarget>;
}

impl IntoAnchorTarget for NodeId {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        Some(AnchorTarget::Node(*self))
    }
}

impl IntoAnchorTarget for Rect {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        Some(AnchorTarget::Rect(*self))
    }
}

impl<T: IntoAnchorTarget> IntoAnchorTarget for Option<T> {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        self.as_ref().and_then(T::anchor_target)
    }
}

impl IntoAnchorTarget for AnchorTarget {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        Some(*self)
    }
}

impl<T: IntoAnchorTarget + Clone + 'static> IntoAnchorTarget for RwSignal<T> {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        self.get().anchor_target()
    }
}

impl<T: IntoAnchorTarget + Clone + 'static> IntoAnchorTarget for Reactive<T> {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        self.get().anchor_target()
    }
}

/// What a component's panel opens beside when its caller names it: anything an [`Anchored`] takes, read again each time the panel is placed, so one held in a signal is followed.
#[derive(Clone)]
pub struct OverlayAnchor(Rc<dyn IntoAnchorTarget>);

impl<T: IntoAnchorTarget + 'static> From<T> for OverlayAnchor {
    fn from(target: T) -> Self {
        Self(Rc::new(target))
    }
}

impl OverlayAnchor {
    /// What it names now, subscribing the caller to a signal it is held in.
    pub fn target(&self) -> Option<AnchorTarget> {
        self.0.anchor_target()
    }
}

/// Where a box drawn in an overlay is set: beside its target on `side`, by the rule [`Anchoring`] states, kept inside the surface's safe area ([`use_safe_area_insets`](crate::use_safe_area_insets)) and inside what [`within`](Self::within) names. What a box's `anchored:` takes, re-read as the box is laid out and drawn, so it follows a target that moves, a surface that is resized and a theme that changes the gap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchored {
    target: Option<AnchorTarget>,
    side: Side,
    or: Option<Side>,
    align: Option<Align>,
    gap: f32,
    edge_margin: f32,
    within: Option<AnchorTarget>,
}

impl Anchored {
    /// Beside `target` on `side`, with no gap, lined up as a panel on that side reads ([`Anchoring::align`](field@Anchoring::align)): with the start of a target it is above or below, centered on one it is beside.
    pub fn new(target: impl IntoAnchorTarget, side: Side) -> Self {
        Self {
            target: target.anchor_target(),
            side,
            or: None,
            align: None,
            gap: 0.0,
            edge_margin: EDGE_MARGIN,
            within: None,
        }
    }

    /// Under `target`, starting where it starts: a menu under its button.
    pub fn below(target: impl IntoAnchorTarget) -> Self {
        Self::new(target, Side::Below)
    }

    /// Under the point `at`, in surface coordinates: a menu asked for at the pointer.
    pub fn at(at: (f32, f32)) -> Self {
        Self::below(Rect::new(at.0, at.1, 0.0, 0.0))
    }

    /// The placement with `gap` logical pixels between the anchor and the panel.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// The placement with the panel aligned to `align`, on whichever side it opens.
    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    /// The placement turned to `side`, on the other axis, where neither the side asked for nor the one across the target holds the panel: a card above a chip, `Anchored::new(chip, Side::Above).or(Side::End)`, or beside it on a bar with no room above or below. The side across from `side` is tried last, and a panel that fits on none of the four goes where the most of it shows. A side on the axis the panel already opens along changes nothing.
    pub fn or(mut self, side: Side) -> Self {
        self.or = Some(side);
        self
    }

    /// The placement with the panel kept `margin` logical pixels from the edges of the area it stays inside, 4 where nothing says so: a panel of a shell's as far from the screen's edge as the shell's bars are, or flush with it at `0.0`.
    pub fn edge_margin(mut self, margin: f32) -> Self {
        self.edge_margin = margin;
        self
    }

    /// Kept inside `area` as well as inside the safe area: a menu that belongs to a pane. A box is followed as it moves and is resized; the safe area alone holds the panel while there is none.
    pub fn within(mut self, area: impl IntoAnchorTarget) -> Self {
        self.within = area.anchor_target();
        self
    }

    /// The placement this reads as now for `placed`, the box set beside the target, following the target's box and the surface's size; `None` while there is no target, or its box is not laid out. A box target is read the way it reads; a rect, which reads no way of its own, the way `placed` does, which is the way the place it is declared reads.
    pub fn anchoring(&self, placed: NodeId) -> Option<Anchoring> {
        let surface = overlay_viewport();
        let (anchor, direction) = match self.target? {
            AnchorTarget::Node(node) => (laid_out(node)?, use_direction_at(node)),
            AnchorTarget::Rect(rect) => (rect, use_direction_at(placed)),
        };
        let area = match self.within {
            Some(AnchorTarget::Node(node)) => laid_out(node),
            Some(AnchorTarget::Rect(rect)) => Some(rect),
            None => None,
        };
        let viewport = area
            .and_then(|area| surface.intersect(area))
            .unwrap_or(surface);
        Some(Anchoring {
            anchor,
            side: self.side,
            or: self.or,
            align: self.align,
            gap: self.gap,
            edge_margin: self.edge_margin,
            viewport,
            direction,
        })
    }
}

/// What an overlay takes from the rest of its surface while it is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// Every press over it and the keyboard, inside itself: a modal.
    Surface,
    /// Presses on its own boxes, and the keyboard as it opens, which Tab may take out into the page: a modeless layer.
    OwnBoxes,
    /// Nothing: a press reaches what is under it unless a child of its content handles it.
    Nothing,
}

/// The overlay's hook into priority pointer routing. Shares the same `Rc<RefCell>` child handles as the `Overlay` widget (`Child` is a cheap clonable handle), so a pointer event dispatched through the sink reaches the very same content the widget renders. `content_rect` is the content container's layout rect, used as the hit-test barrier (a full-viewport scrim blocks everything; an anchored panel only itself).
struct OverlaySinkImpl {
    content_rect: ReadSignal<Rect>,
    children: RefCell<TrackedChildren>,
    holds: Holds,
    content: NodeId,
    // What a press away from a modeless layer does and closes: the press finds nothing of the layer, so it hears of it here rather than through a backdrop.
    away: Option<(PressAway, Rc<Dismissal>)>,
    away_press: RefCell<Option<HeldStroke>>,
}

impl OverlaySinkImpl {
    fn dispatch_to_content(&self, event: &Event) -> EventResult {
        if !receives_input(self.content) {
            return withhold(event, |event| {
                dispatch_container_event(&mut self.children.borrow_mut(), event)
            });
        }
        dispatch_container_event(&mut self.children.borrow_mut(), event)
    }

    /// Whether one of the modeless layer's boxes is under `(x, y)`, which keeps the point from the page whether or not the box answered it.
    fn covers(&self, x: f32, y: f32) -> bool {
        receives_input(self.content) && crate::pointer::covered_by(&self.children.borrow(), x, y)
    }

    /// What the layer answers to `event`: what its content did, and a modeless one also keeps what lands on one of its boxes.
    fn answer(&self, event: &Event) -> EventResult {
        let result = self.dispatch_to_content(event);
        if self.holds == Holds::Surface {
            return result;
        }
        let Some((x, y)) = event.point().map(|(x, y)| (x as f32, y as f32)) else {
            return result;
        };
        // A box answers the move that takes the pointer off it as well, and that one is for whatever it lands on.
        if event.leaving().is_some() && !self.covers(x, y) {
            return EventResult::Ignored;
        }
        if self.holds == Holds::Nothing || result == EventResult::Handled {
            return result;
        }
        if self.covers(x, y) {
            return EventResult::Handled;
        }
        if matches!(event, Event::PointerPressed { .. }) {
            self.press_away(event, x, y);
        }
        result
    }

    /// Does what a press away from a modeless layer does, for the press `event` that found nothing of it, unless it is on the control the layer was opened from, whose own press closes it.
    fn press_away(&self, event: &Event, x: f32, y: f32) {
        let (Some((press_away, dismissal)), Some(press)) = (&self.away, AwayPress::begun_by(event))
        else {
            return;
        };
        let content = self.content;
        let off_owner = {
            let dismissal = Rc::clone(dismissal);
            move |x: f32, y: f32| {
                receives_input(content)
                    && !dismissal
                        .owner
                        .get()
                        .is_some_and(|owner| crate::input_region::pointable(owner, x, y))
            }
        };
        if !off_owner(x, y) {
            return;
        }
        let dismiss = {
            let dismissal = Rc::clone(dismissal);
            move || {
                dismissal
                    .dismiss
                    .run(CloseRequest::new(CloseCause::PressAway))
            }
        };
        match press_away {
            PressAway::Holds => {}
            PressAway::DismissesOnPress => dismiss(),
            PressAway::DismissesOnRelease => {
                let children = self.children.borrow().clone();
                let taken_back = Cell::new(false);
                // The page has the rest of the stroke, so the layer follows it past where events are routed.
                let stroke = HoldStroke::of(press.button).hold(move |held| match held {
                    StrokeEvent::Moved(at) => {
                        taken_back.set(taken_back.get() || !press.holds_at(at))
                    }
                    StrokeEvent::Released((x, y)) => {
                        let away = off_owner(x, y) && !crate::pointer::covered_by(&children, x, y);
                        if away && !taken_back.get() {
                            dismiss();
                        }
                    }
                    StrokeEvent::Canceled => {}
                });
                self.away_press.replace(Some(stroke));
            }
        }
    }
}

impl OverlaySink for OverlaySinkImpl {
    fn content_rect(&self) -> Rect {
        if !receives_input(self.content) {
            return Rect::default();
        }
        // `peek`, not `get`: routing runs during batched event dispatch, not inside a tracking effect.
        self.content_rect.peek()
    }

    fn dispatch(&self, event: &Event) -> EventResult {
        let mark = pointer_trace::mark(event);
        let result = self.answer(event);
        match result == EventResult::Handled || self.blocking() {
            true => mark.landed(self.content),
            false if matches!(event, Event::PointerPressed { .. }) => mark.passed_through(),
            false => {}
        }
        result
    }

    fn blocking(&self) -> bool {
        self.holds == Holds::Surface
    }

    fn drawn_boxes(&self) -> Vec<Rect> {
        match receives_input(self.content) {
            true => standing_boxes(vec![self.content]),
            false => Vec::new(),
        }
    }
}

/// The boxes the overlays and fixed layers of the surface entered now draw over its page, and those of every surface nested in `frame`, the frame it drew, each in the surface's coordinates and cut to it: a box that fills the whole surface, such as a scrim, is looked through to the boxes standing on it, and an overlay playing its exit draws nothing.
///
/// A surface nested in the frame ([`DrawCommand::PushSurface`](renderer_core::DrawCommand::PushSurface)) is read in its own world, or, for a [foreign](crate::ForeignSurface) one, as it reports itself, and placed where the frame shows it, as a reader's snapshot places it: a sheet open in a canvas the window shows is a box of the window's.
pub fn overlaid_boxes(frame: &[renderer_core::DrawCommand]) -> Vec<Rect> {
    let surface = layout_reactive::peek_surface_size();
    let whole = Rect::new(0.0, 0.0, surface.width, surface.height);
    let nested = crate::accessibility::nested_surfaces(frame)
        .into_iter()
        .flat_map(|nested| {
            let inner = match nested.foreign() {
                Some(foreign) => foreign.overlaid_boxes(),
                None => nested
                    .with_entered(|| overlaid_boxes(&frame[nested.commands.clone()]))
                    .unwrap_or_default(),
            };
            inner
                .into_iter()
                .map(move |drawn| nested.place_rect(drawn))
                .collect::<Vec<_>>()
        });
    ui_tree::drawn_by_overlays()
        .into_iter()
        .chain(nested)
        .filter_map(|drawn| drawn.intersect(whole))
        .filter(|drawn| drawn.width > 0.0 && drawn.height > 0.0)
        .collect()
}

/// How near an edge of the surface a box has to reach to count as filling the surface, so that layout rounding does not decide it.
const FILLS_WITHIN: f32 = 0.5;

/// The boxes `roots` and what they hold draw over the page, in surface coordinates, as drawn: each shown box that is smaller than the surface, and for one that fills it or has no size of its own, such as a scrim or the box an overlay lays its content out in, the boxes inside it.
pub(crate) fn standing_boxes(roots: Vec<NodeId>) -> Vec<Rect> {
    let surface = layout_reactive::peek_surface_size();
    let fills = |rect: Rect| {
        rect.x <= FILLS_WITHIN
            && rect.y <= FILLS_WITHIN
            && rect.x + rect.width >= surface.width - FILLS_WITHIN
            && rect.y + rect.height >= surface.height - FILLS_WITHIN
    };
    let mut boxes = Vec::new();
    let mut open = roots;
    while let Some(node) = open.pop() {
        if peek_hidden(node) {
            continue;
        }
        match visible_rect(node) {
            Some(rect) if rect.width > 0.0 && rect.height > 0.0 && !fills(rect) => boxes.push(rect),
            _ => open.extend(layout_reactive::children(node)),
        }
    }
    boxes
}

/// The control an overlay was opened from: a box, one held in an `Option`, the signal a box writes its node into (`track_node_id:`), naming none while it holds none, or a memo of one, for an overlay that moves from control to control.
pub trait IntoOverlayOwner {
    /// The control the overlay was opened from, or `None` while there is none, read reactively.
    fn overlay_owner(&self) -> Option<NodeId>;
}

impl IntoOverlayOwner for NodeId {
    fn overlay_owner(&self) -> Option<NodeId> {
        Some(*self)
    }
}

impl IntoOverlayOwner for Option<NodeId> {
    fn overlay_owner(&self) -> Option<NodeId> {
        *self
    }
}

impl IntoOverlayOwner for RwSignal<Option<NodeId>> {
    fn overlay_owner(&self) -> Option<NodeId> {
        self.get()
    }
}

impl IntoOverlayOwner for reactive_core::Reactive<Option<NodeId>> {
    fn overlay_owner(&self) -> Option<NodeId> {
        self.get()
    }
}

impl IntoOverlayOwner for reactive_core::Memo<Option<NodeId>> {
    fn overlay_owner(&self) -> Option<NodeId> {
        self.get()
    }
}

/// What a dismissable overlay does to the rest of its surface while it is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modality {
    /// Shuts it out: every press over the surface is the overlay's, Tab stays inside it, and a reader hears nothing behind it, which a document makes inert. A dialog, a menu.
    Modal,
    /// Leaves it usable: only a press on the overlay's own boxes is its, Tab walks out of it into the page and back, the overlay's stops coming after the page's, Escape and Back reach it only while the keyboard is inside it or on the control it was opened from, and a reader still hears the page. A panel worked on beside the page.
    Modeless,
}

impl Modality {
    /// What a press away from what the overlay holds does when the overlay says nothing: it dismisses a modal one as it is let go, and leaves a modeless one up, since the page it leaves usable is what such a press is for. A menu says [`DismissesOnPress`](PressAway::DismissesOnPress).
    pub fn press_away(self) -> PressAway {
        match self {
            Self::Modal => PressAway::DismissesOnRelease,
            Self::Modeless => PressAway::Holds,
        }
    }
}

/// The see-through sheet a dismissable overlay lays what it holds out in, by `style`, as large as the surface however much it holds: a press on it rather than on what it holds runs `dismiss` as `press_away` says.
fn backdrop(
    style: &LayoutStyle,
    dismiss: KeptHandler<fn(CloseRequest)>,
    press_away: PressAway,
    children: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let sheet = crate::StyledContainer::new(
        sheet_style(style.clone()),
        |_| renderer_core::RectStyle::default(),
        children,
    )?;
    Ok(Box::new(sheet.on_press_away(press_away, move || {
        dismiss.run(CloseRequest::new(CloseCause::PressAway))
    })))
}

/// The overlay's own layout style as its sheet lays out by it: stretched over the surface the overlay fills, however much it holds.
fn sheet_style(style: LayoutStyle) -> LayoutStyle {
    style.grow(1.0).min_width(0.0).min_height(0.0)
}

/// A top layer: its content is laid out out-of-flow, filling the surface, and hoisted to the top at compose time — drawn above everything and free of any ancestor clip/transform. A base primitive: unstyled; wrap content in a `box` for a scrim/panel, and position it with normal flex (`align`/`justify`).
///
/// The content is a layout root of its own, laid out against the surface (see [`layout_reactive::lay_out_against_surface`]) rather than inside the box it is declared in or the app's root — so an overlay declared deep in the tree (e.g. inside a reactive `if`) covers the whole surface whatever size the app's root is, its scrim and its hit-testing are the surface's, and the room an anchored panel flips into is the surface's safe area. The widget hands the box it is declared in only an empty placeholder, which takes no room in the flow, so it never affects sibling layout. Its content still inherits from that placeholder, as a scroll's content inherits from its area: a `theme:`, a text style, a `dir:` or a `lang:` around where the overlay is declared reaches what it shows.
///
/// Every constructor takes the content as a builder the overlay runs once, where no [`Membership`](crate::Membership) is in force: a menu opened from a toolbar button holds items that are not members of that toolbar, while the theme and every ordinary context reach them as they would inline.
///
/// Positioned pointer events reach the content with priority via a thread-local overlay registry (see `ui_tree::overlay_dispatch`): a click on the overlay is routed here before the main tree walk and does not fall through to the content behind it, so a scrim that fills the viewport reads as a modal.
///
/// Variants (all are hoisted the same way, they differ in how they route clicks and where the content sits):
/// - [`Overlay::new`] — modal: blocks every click inside its content rect (a full-viewport scrim), holds the keyboard inside itself, and marks its top boxes [`Modal`](renderer_core::Modal), so a document makes the rest of the surface inert while it shows.
/// - [`Overlay::dismissable`] — something asks it to close, and its [`Modality`] says whether it holds the surface as a modal does or takes only the presses on its own boxes and lets Tab out into the page.
/// - [`Overlay::disclosed`] — a modeless one that leaves the keyboard where it is as it opens, for what a control shows over the page while the pointer rests on it or it is pressed.
/// - [`Overlay::click_through`] — fills the viewport like a modal and takes no pointer, so whatever its content places anywhere on the surface leaves the tree behind it usable.
pub struct Overlay {
    placeholder: NodeId,
    content: NodeId,
    /// The sheet a modal dismissable overlay lays what it holds out on, which its own layout style lays out in place of the content.
    sheet: Option<NodeId>,
    children: TrackedChildren,
    // Registry id for priority pointer routing; removed on drop.
    overlay_id: u64,
    // Focus-scope registration, withdrawn on drop alongside the pointer one.
    focus_scope: crate::focus::ScopeId,
    walked: Walked,
    /// The control it was opened from, which a disclosed one is read right after on a document.
    owner: RwSignal<Option<NodeId>>,
    home: HomeSurface,
    dismissal: Option<Rc<Dismissal>>,
    _input: InputHandle,
}

/// What closes a dismissable overlay, where on the dismiss stack it stands — within the control it was opened from once that is named, within its own content until then — and where the keyboard has to be for it to hear Escape.
struct Dismissal {
    dismiss: KeptHandler<fn(CloseRequest)>,
    /// Where the keyboard has to be while it names no control it was opened from.
    heard: Heard,
    layer: NodeId,
    registration: Cell<Option<DismissRegistration>>,
    owner: Cell<Option<NodeId>>,
}

impl Dismissal {
    fn new(dismiss: KeptHandler<fn(CloseRequest)>, heard: Heard, content: NodeId) -> Rc<Self> {
        let dismissal = Rc::new(Self {
            dismiss,
            heard,
            layer: content,
            registration: Cell::new(None),
            owner: Cell::new(None),
        });
        dismissal.register();
        dismissal
    }

    /// The box it stands within on the dismiss stack, and where the keyboard has to be for it to hear Escape.
    fn placed(&self) -> (NodeId, Heard) {
        match self.owner.get() {
            Some(owner) => (owner, self.heard.opened_from(owner)),
            None => (self.layer, self.heard),
        }
    }

    fn register(&self) {
        drop(self.registration.take());
        let (within, heard) = self.placed();
        self.registration
            .set(Some(DismissRegistration::heard_within(
                within,
                heard,
                self.dismiss.clone(),
            )));
    }

    fn opened_from(&self, owner: Option<NodeId>) {
        self.owner.set(owner);
        let registration = self.registration.take();
        if let Some(registration) = &registration {
            let (within, heard) = self.placed();
            registration.hear_within(within, heard);
        }
        self.registration.set(registration);
    }

    /// Takes the overlay off the dismiss stack while it plays its exit, so Escape and Back reach what is under it.
    fn withdraw(&self) {
        drop(self.registration.take());
    }

    /// Puts an overlay turned back mid-exit on top of the dismiss stack again.
    fn restore(&self) {
        self.register();
    }
}

impl Overlay {
    /// A modal overlay: the content fills the viewport and blocks every click behind it.
    pub fn new(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::build(layout_style, content, Holds::Surface, Walked::Trapped, None)
    }

    /// An overlay that something asks to close: Escape and Back run `dismiss`, which closes it by taking it out, or [holds](CloseRequest::hold) it open. It takes the keyboard as it opens, onto the first stop inside it unless what it holds took the keyboard itself, showing it there only as the focus it takes over showed it, so one opened with a press shows no ring; and as it goes it gives the keyboard back to where it was, unless the keyboard went somewhere else while it was open.
    ///
    /// A [modal](Modality::Modal) one lays what it holds out on a sheet as large as the surface, and a press on the sheet runs `dismiss` as `press_away` says. A [modeless](Modality::Modeless) one lays what it holds out over the surface as the layout style places it and takes only a press on its own boxes, as a box of the page would: a press anywhere else reaches the page, and runs `dismiss` as `press_away` says. Escape and Back run `dismiss` only while the keyboard is inside it or on the control it was [opened from](Self::owned_by), and are the page's while it is anywhere else on the page.
    #[track_caller]
    pub fn dismissable(
        layout_style: LayoutStyle,
        dismiss: impl Into<KeptHandler<fn(CloseRequest)>>,
        modality: Modality,
        press_away: PressAway,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        let (holds, walked) = match modality {
            Modality::Modal => (Holds::Surface, Walked::Trapped),
            Modality::Modeless => (Holds::OwnBoxes, Walked::AfterPage),
        };
        Self::build(
            layout_style,
            content,
            holds,
            walked,
            Some(Dismiss {
                handler: dismiss.into(),
                press_away,
                arrival: Arrival::TakesKeyboard,
            }),
        )
    }

    /// A [modeless](Modality::Modeless) overlay holding what the control it was [opened from](Self::owned_by) discloses, as a navigation menu's panel under its item: it leaves the keyboard where it is as it opens, so a pointer resting on that control opens it without moving focus, and is otherwise the modeless one [`dismissable`](Self::dismissable) makes. Only a press on its own boxes is its, its stops come right after that control's, before whatever follows it, as a disclosure's content follows its button (after the page's while it names none), Escape and Back run `dismiss` only while the keyboard is inside it or on that control, `press_away` says what a press anywhere else does, and as it goes it gives the keyboard back to where it was as it opened while the keyboard is still inside it. A document puts what it holds right after that control, so the browser's own Tab walks it there too.
    #[track_caller]
    pub fn disclosed(
        layout_style: LayoutStyle,
        dismiss: impl Into<KeptHandler<fn(CloseRequest)>>,
        press_away: PressAway,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::build(
            layout_style,
            content,
            Holds::OwnBoxes,
            Walked::AfterOwner,
            Some(Dismiss {
                handler: dismiss.into(),
                press_away,
                arrival: Arrival::LeavesKeyboard,
            }),
        )
    }

    /// An overlay whose content fills the viewport, as a modal's does, but takes no pointer of its own: an event reaches what is behind it unless a child of the content handles it. For something drawn over the whole surface that only follows what the user does, such as the label carried with a drag, or for a box set beside its trigger with [`anchored`](crate::StyledContainer::anchored) that shows because the pointer is near, such as a tooltip's bubble.
    pub fn click_through(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::build(layout_style, content, Holds::Nothing, Walked::InPlace, None)
    }

    fn build(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
        holds: Holds,
        walked: Walked,
        dismiss: Option<Dismiss>,
    ) -> Result<Self, LayoutError> {
        let modal = holds == Holds::Surface;
        let on_sheet = modal && dismiss.is_some();
        let back = dismiss.as_ref().and(crate::focus::remember());
        let takes_keyboard = dismiss
            .as_ref()
            .is_some_and(|dismiss| dismiss.arrival == Arrival::TakesKeyboard);
        let mut sheet = None;
        let children = crate::children::outside_memberships(|| {
            let children = crate::presence::on_own_layer(content)?;
            let children = match &dismiss {
                Some(dismiss) if on_sheet => {
                    let backdrop = backdrop(
                        &layout_style,
                        dismiss.handler.clone(),
                        dismiss.press_away,
                        children,
                    )?;
                    sheet = Some(backdrop.layout_node());
                    vec![backdrop]
                }
                _ => children,
            };
            // Marked before the content is mounted, which draws it: a box drawn before its mark never reads it.
            let nodes = children.iter().map(|child| child.layout_node());
            match (holds, children.first().map(|child| child.layout_node())) {
                (Holds::Surface, Some(first)) => {
                    nodes.for_each(|node| crate::annotation::mark_modal(node, first))
                }
                (Holds::OwnBoxes, _) => nodes.for_each(crate::annotation::mark_modeless),
                (Holds::Surface, None) | (Holds::Nothing, _) => {}
            }
            Ok(children)
        })?;
        let (content, content_rect, children) = register_container(
            match sheet {
                Some(_) => LayoutStyle::column(),
                None => layout_style,
            },
            children,
        )?;
        let (placeholder, _rect) = crate::context::new_leaf(LayoutStyle::new())?;
        let mut input = crate::context::stand_against_surface(content, placeholder)?;
        let press_away = dismiss.as_ref().map(|dismiss| dismiss.press_away);
        let heard = match holds {
            Holds::OwnBoxes => Heard::FromInside(content),
            Holds::Surface | Holds::Nothing => Heard::Anywhere,
        };
        let dismissal = dismiss.map(|dismiss| Dismissal::new(dismiss.handler, heard, content));
        let departure = Departure::current();
        let leaving = {
            let departure = departure.clone();
            move || departure.as_ref().is_some_and(Departure::is_leaving)
        };

        // The sink shares the same child handles as the widget.
        let sink: Rc<dyn OverlaySink> = Rc::new(OverlaySinkImpl {
            content_rect,
            children: RefCell::new(children.clone()),
            holds,
            content,
            away: press_away
                .zip(dismissal.clone())
                .filter(|_| holds == Holds::OwnBoxes),
            away_press: RefCell::new(None),
        });
        let overlay_id = register_overlay(sink);
        // Named by node rather than by the ids inside it: the children were built before this overlay existed, so ancestry has to answer at the moment Tab is pressed.
        let focus_scope = crate::focus::register_layer(content, move || !leaving(), walked);
        if modal {
            input.answer(content, content_rect, Answering::Watches);
        }

        let back = Rc::new(Cell::new(back));
        if dismissal.is_some() {
            if takes_keyboard {
                take_keyboard(content, modal);
            }
            let back = Rc::clone(&back);
            reactive_core::on_cleanup(move || give_keyboard_back(content, back.get()));
        }
        if let Some(departure) = departure {
            let gone = {
                let departure = departure.clone();
                move || departure.is_leaving()
            };
            for child in &children {
                crate::annotation::withdrawn_while(child.node(), gone.clone());
            }
            let dismissal = dismissal.clone();
            let shown = Cell::new(true);
            reactive_core::effect(move || {
                let leaving = departure.is_leaving();
                if shown.replace(!leaving) == !leaving {
                    return;
                }
                let Some(dismissal) = &dismissal else {
                    return;
                };
                reactive_core::untrack(|| match leaving {
                    true => {
                        dismissal.withdraw();
                        give_keyboard_back(content, back.get());
                    }
                    false => {
                        back.set(crate::focus::remember());
                        if takes_keyboard {
                            take_keyboard(content, modal);
                        }
                        dismissal.restore();
                    }
                });
            });
        }
        Ok(Overlay {
            placeholder,
            content,
            sheet,
            children,
            overlay_id,
            focus_scope,
            walked,
            owner: reactive_core::signal(None),
            home: HomeSurface::here(),
            dismissal,
            _input: input,
        })
    }
}

/// What closes a dismissable overlay, what a press away from it does, and whether it takes the keyboard as it opens.
struct Dismiss {
    handler: KeptHandler<fn(CloseRequest)>,
    press_away: PressAway,
    arrival: Arrival,
}

/// Where the keyboard goes as a dismissable overlay opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Arrival {
    /// Into what it holds: a dialog, a menu, a drawer.
    TakesKeyboard,
    /// Nowhere: it stays on the control that disclosed what the overlay holds, or wherever it was.
    LeavesKeyboard,
}

/// Takes the keyboard into `content` as a dismissable overlay opens, unless what it holds took it already. A modal one with nothing to take it leaves it on the control it was [opened from](Overlay::owned_by) or nowhere, so no key reaches what the overlay covers.
fn take_keyboard(content: NodeId, modal: bool) {
    if crate::focus::holds_within(content) || crate::focus::pass_to_first_in(content) {
        return;
    }
    if modal {
        // The control it is opened from, which keeps the keyboard, is named once it is built.
        reactive_core::after_settle(crate::focus::release_shut_out);
    }
}

/// Gives the keyboard back to `back` as a dismissable overlay goes, unless it went somewhere else while the overlay was open.
fn give_keyboard_back(content: NodeId, back: Option<crate::focus::Remembered>) {
    if let Some(back) = back
        && crate::focus::left_within(content)
    {
        back.restore();
    }
}

impl Overlay {
    /// Declares the control this overlay was opened from, which stays in what a reader is told while the overlay holds focus inside itself, from which Escape and Back reach a [modeless](Modality::Modeless) one as they do from inside it, and which a [disclosed](Self::disclosed) one's stops follow. Read reactively, so an overlay that moves from one control to another, as a menu's one panel moves from item to item, follows it. See [`focus::set_scope_owner`](crate::focus::set_scope_owner).
    pub fn owned_by(self, owner: impl IntoOverlayOwner + 'static) -> Self {
        let (scope, dismissal, followed) = (self.focus_scope, self.dismissal.clone(), self.owner);
        let children: Vec<NodeId> = self.children.iter().map(|child| child.node()).collect();
        reactive_core::effect(move || {
            let owner = owner.overlay_owner();
            reactive_core::untrack(|| {
                crate::focus::set_scope_owner(scope, owner);
                if let Some(dismissal) = &dismissal {
                    dismissal.opened_from(owner);
                }
                for &child in &children {
                    crate::annotation::modal_opened_from(child, owner);
                }
                if followed.peek() != owner {
                    followed.set(owner);
                }
            });
        });
        self
    }

    /// Keeps the overlay's own layout style, the one its constructor took, which lays out what it holds against the surface, in step with the reactive state it was built from, as [`FixedLayer::styled_by`](crate::FixedLayer::styled_by) keeps a layer's.
    pub fn styled_by(self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        match self.sheet {
            Some(sheet) => {
                crate::styled_container::style_follows(sheet, move || sheet_style(style()))
            }
            None => crate::styled_container::style_follows(self.content, style),
        }
        self
    }

    /// The root its content hangs from. What a caller asks for to reason about the content by ancestry — autofocusing what is inside it, say — since [`layout_node`](LayoutItem::layout_node) is an empty placeholder.
    pub fn content_node(&self) -> NodeId {
        self.content
    }
}

impl LayoutItem for Overlay {
    fn layout_node(&self) -> NodeId {
        self.placeholder
    }

    /// Reached through the overlay registry ahead of the tree walk; its place in the tree covers nothing.
    fn occludes(&self) -> bool {
        false
    }
}

impl Component for Overlay {
    fn view(&self) -> RenderNode {
        // A root of its own, it is not hidden by a box hiding where it was declared unless it asks.
        if use_hidden(self.placeholder) {
            return RenderNode::Empty;
        }
        let boundaries = self.children.iter().map(|c| c.segment.boundary());
        if self.walked != Walked::AfterOwner {
            return RenderNode::overlay(boundaries);
        }
        let content = crate::element::disclosed_by(self.content, self.owner.get());
        RenderNode::overlay([RenderNode::element(content, boundaries)])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // Positioned pointer events already arrive with priority through the overlay registry, so dispatching them here too would double-fire. Non-positioned ones still flow through the tree.
        if event.point().is_some() {
            return EventResult::Ignored;
        }
        if !receives_input(self.content) {
            return withhold(event, |event| {
                dispatch_container_event(&mut self.children, event)
            });
        }
        dispatch_container_event(&mut self.children, event)
    }

    fn debug_name(&self) -> &'static str {
        "Overlay"
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.home.with_entered(|| {
            unregister_overlay(self.overlay_id);
            crate::focus::unregister_scope(self.focus_scope);
        });
    }
}

#[cfg(test)]
#[path = "overlay.test.rs"]
mod tests;

#[cfg(test)]
#[path = "overlay.exit.test.rs"]
mod exit_tests;

#[cfg(test)]
#[path = "overlay.modeless.test.rs"]
mod modeless_tests;

#[cfg(test)]
#[path = "overlay.overlaid.test.rs"]
mod overlaid_tests;

#[cfg(test)]
#[path = "overlay.styled.test.rs"]
mod styled_tests;

#[cfg(test)]
#[path = "overlay.disclosed.test.rs"]
mod disclosed_tests;

#[cfg(test)]
#[path = "overlay.drag.test.rs"]
mod drag_tests;

#[cfg(test)]
#[path = "overlay.press_away.test.rs"]
mod press_away_tests;

#[cfg(test)]
#[path = "overlay.wheel.test.rs"]
mod wheel_tests;

#[cfg(test)]
#[path = "overlay.autofocus.test.rs"]
mod autofocus_tests;

#[cfg(test)]
#[path = "overlay.turning.test.rs"]
mod turning_tests;
