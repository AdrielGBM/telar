//! Pointer state and dispatch: which buttons are down, whether the pointer can hover, what is occluded, and how an event reaches children.

use std::cell::Cell;

use geometry_core::{Rect, Transform};
use platform_core::{Event, PointerButton, PointerHover, PointerSource};
use reactive_core::{RwSignal, detached, signal};
use ui_tree::EventResult;

use crate::input_region;
use crate::layout_item::{Child, TrackedChildren};
use crate::pointer_trace;

/// Which pointer buttons are held right now.
///
/// The pointer's half of [`crate::modifiers`], and there for the same reason: a gesture that behaves one way per button has to ask, and the callbacks it is written against report *where* the pointer is, not *what* started it. A modeler is the case — drag to orbit, right-drag to pan — and widening `on_drag` to carry a button would make the whole catalog pay for a question two widgets ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerButtons {
    /// The main button, usually the left.
    pub primary: bool,
    /// The secondary button, usually the right.
    pub secondary: bool,
    /// The auxiliary button, usually the wheel button.
    pub auxiliary: bool,
}

impl PointerButtons {
    /// Whether any button at all is down.
    pub fn any(self) -> bool {
        self.primary || self.secondary || self.auxiliary
    }

    fn slot(&mut self, button: &PointerButton) -> &mut bool {
        match button {
            PointerButton::Primary => &mut self.primary,
            PointerButton::Secondary => &mut self.secondary,
            PointerButton::Auxiliary => &mut self.auxiliary,
        }
    }

    pub(crate) fn holds(self, button: &PointerButton) -> bool {
        match button {
            PointerButton::Primary => self.primary,
            PointerButton::Secondary => self.secondary,
            PointerButton::Auxiliary => self.auxiliary,
        }
    }

    pub(crate) fn with(mut self, button: &PointerButton) -> Self {
        *self.slot(button) = true;
        self
    }
}

reactive_core::dropless_thread_local! {
    /// Set while a move is being dispatched into a subtree that something else is drawn over. See [`pointer_occluded`].
    static OCCLUDED: Cell<bool> = const { Cell::new(false) };
    static BUTTONS: Cell<PointerButtons> = const {
        Cell::new(PointerButtons { primary: false, secondary: false, auxiliary: false })
    };
    static POSITION: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
    static HOVER: RwSignal<PointerHover> = detached(|| signal(PointerHover::Available));
    static POINTING: RwSignal<Pointing> = detached(|| signal(Pointing::Mouse));
    static TOUCH_PRESSES: Cell<u64> = const { Cell::new(0) };
}

/// One press of a finger, told apart from every other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TouchPress(u64);

/// How the pointer is being used, from the last thing it did that says so: a mouse moved or pressed, or a finger pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointing {
    Mouse,
    Touch(TouchPress),
}

/// Reactive read of how the pointer is being used.
pub(crate) fn pointing() -> Pointing {
    POINTING.with(|pointing| pointing.get())
}

/// Non-reactive [`pointing`], for the press being dispatched.
pub(crate) fn pointing_now() -> Pointing {
    POINTING.with(|pointing| pointing.peek())
}

/// Whether a finger or a pen on the screen is what the pointer last was, rather than a mouse: for a press that means another thing under each, as one that chooses a range with a mouse scrolls with a finger. Read where the press is heard, it follows nothing.
pub fn pointer_is_finger() -> bool {
    matches!(pointing_now(), Pointing::Touch(_))
}

fn set_pointing(now: Pointing) {
    POINTING.with(|pointing| {
        if pointing.peek() != now {
            pointing.set(now);
        }
    });
}

fn observe_pointing(event: &Event) {
    // Another button pressed while the primary one is held begins no stroke of its own.
    if let Event::PointerPressed { button, .. } = event
        && (*button == PointerButton::Primary || !pointer_buttons().primary)
    {
        crate::press::stroke_began();
    }
    match event {
        Event::PointerPressed {
            source: PointerSource::Touch { .. },
            ..
        } => {
            let press = TOUCH_PRESSES.with(|count| {
                count.set(count.get() + 1);
                TouchPress(count.get())
            });
            set_pointing(Pointing::Touch(press));
        }
        Event::PointerPressed {
            source: PointerSource::Mouse,
            ..
        }
        | Event::PointerMoved {
            source: PointerSource::Mouse,
            ..
        } => set_pointing(Pointing::Mouse),
        _ => {}
    }
}

/// Records whether the pointer can hover, as the platform reported it. The runner calls this; a test or a tool without one can call it to stand in for the platform.
pub fn set_pointer_hover(hover: PointerHover) {
    HOVER.with(|current| {
        if current.peek() != hover {
            current.set(hover);
        }
    });
}

/// Reactive read of whether the pointer can hover: [`PointerHover::Available`] until the platform reports otherwise.
pub fn use_pointer_hover() -> PointerHover {
    HOVER.with(|hover| hover.get())
}

/// Non-reactive [`use_pointer_hover`], for event handlers and bridges.
pub fn peek_pointer_hover() -> PointerHover {
    HOVER.with(|hover| hover.peek())
}

/// Records what `event` says about the buttons and where the pointer is. The runner calls this for every event before dispatch, so a handler running on this very event already sees the state it establishes.
pub fn observe_pointer(event: &Event) {
    observe_pointing(event);
    if matches!(event, Event::PointerPressed { .. } | Event::Scrolled { .. }) {
        crate::link::reader_moved();
    }
    match event {
        Event::PointerPressed { .. } => crate::focus::press_began(),
        Event::PointerReleased { .. } | Event::FocusChanged { is_focused: false } => {
            crate::focus::press_ended();
        }
        _ => {}
    }
    if let Event::PointerMoved { x, y, .. }
    | Event::PointerPressed { x, y, .. }
    | Event::PointerReleased { x, y, .. } = event
    {
        POSITION.with(|p| p.set(Some((*x as f32, *y as f32))));
    }
    BUTTONS.with(|b| {
        let mut held = b.get();
        match event {
            Event::PointerPressed { button, .. } => *held.slot(button) = true,
            Event::PointerReleased { button, .. } => *held.slot(button) = false,
            // A window that loses focus never sends the releases for what was down. `CursorLeft` is deliberately absent: crossing the border does not lift a button, and a live drag would lose which button started it.
            Event::FocusChanged { is_focused: false } => held = PointerButtons::default(),
            _ => return,
        }
        b.set(held);
    });
}

/// The pointer buttons held right now.
pub fn pointer_buttons() -> PointerButtons {
    BUTTONS.with(|b| b.get())
}

/// Where the pointer was at the last event that placed it, in surface coordinates, or `None` before any did: what a menu opened by a secondary press is placed at, since the press handler is told the button but not the point.
pub fn pointer_position() -> Option<(f32, f32)> {
    POSITION.with(Cell::get)
}

/// Runs `dispatch` with the pointer where `event`, in a surface's own coordinates, places it, and puts back where it was in the space outside after: a surface shown offset or zoomed inside another reads [`pointer_position`] in its own coordinates while an event crosses it, as its boxes are laid out in them.
pub(crate) fn placed_by<R>(event: &Event, dispatch: impl FnOnce() -> R) -> R {
    let (Event::PointerMoved { x, y, .. }
    | Event::PointerPressed { x, y, .. }
    | Event::PointerReleased { x, y, .. }) = event
    else {
        return dispatch();
    };
    let outside = POSITION.with(|p| p.replace(Some((*x as f32, *y as f32))));
    let answer = dispatch();
    POSITION.with(|p| p.set(outside));
    answer
}

/// Drops the button state; parallels the other per-tree resets on teardown and hot reload.
pub fn reset_pointer() {
    BUTTONS.with(|b| b.set(PointerButtons::default()));
    POSITION.with(|p| p.set(None));
    set_pointing(Pointing::Mouse);
    crate::press::stroke_began();
}

/// Whether the move being dispatched right now landed on something drawn in front of this widget.
///
/// A move is broadcast to every child, not only the one under the pointer, because a widget that armed a press or began a drag has to keep receiving them after the pointer leaves its box (pointer capture). That is right for the gesture and wrong for hover: two overlapping boxes would both read the same move as *the pointer is over me*, and a viewport would highlight the face behind the panel the user is pointing at. The container marks the covered subtrees as it broadcasts, and the widgets that track hover ask here.
pub fn pointer_occluded() -> bool {
    OCCLUDED.with(|c| c.get())
}

pub(crate) struct OccludedGuard(bool);

impl Drop for OccludedGuard {
    fn drop(&mut self) {
        OCCLUDED.with(|c| c.set(self.0));
    }
}

/// Marks everything dispatched until the guard drops as covered. Set-only on the way down: a subtree inside something covered is covered too, whatever its own children are stacked like.
pub(crate) fn occlude() -> OccludedGuard {
    OccludedGuard(OCCLUDED.with(|c| c.replace(true)))
}

/// Runs `dispatch` with everything it reaches covered, as a container covers the children stacked under a sibling: how a tree hears a hover the overlay layer took, the pointer's or a drag's ([`Event::leaving`]).
///
/// The tree is told rather than skipped, because a hover is the only way a box hears that it went: skipped, a box hovered when the pointer slid onto a dropdown or a bar fixed over it would keep its hover and its cursor until the pointer came back. Covered, its hover settles, and a gesture it is running keeps tracking the pointer.
pub fn covered<R>(dispatch: impl FnOnce() -> R) -> R {
    let _covered = occlude();
    dispatch()
}

/// Applies the full affine inverse of `matrix` to all pointer-coordinate events. Returns `None` for non-pointer events or when `matrix` is degenerate (det ≈ 0), so callers fall back to the original.
///
/// Public because a component that paints a subtree under a [`RenderNode::Transform`](ui_tree::RenderNode::Transform) it chose itself — a hand-placed rail or panel, rather than a laid-out one — has to put the same transform's inverse on the events it forwards there, or its hit-testing drifts from what is on screen.
pub fn transform_pointer(event: &Event, matrix: Transform) -> Option<Event> {
    let inv = matrix.invert()?;
    // In f64 so pointer coordinates keep their precision; `Transform::apply` would round-trip through f32.
    let apply = |world_x: f64, world_y: f64| -> (f64, f64) {
        let local_x = inv.a as f64 * world_x + inv.c as f64 * world_y + inv.e as f64;
        let local_y = inv.b as f64 * world_x + inv.d as f64 * world_y + inv.f as f64;
        (local_x, local_y)
    };
    match event {
        Event::PointerMoved { x, y, source } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::PointerMoved {
                x: local_x,
                y: local_y,
                source: source.clone(),
            })
        }
        Event::PointerPressed {
            x,
            y,
            button,
            source,
            count,
        } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::PointerPressed {
                x: local_x,
                y: local_y,
                button: *button,
                source: source.clone(),
                count: *count,
            })
        }
        Event::PointerReleased {
            x,
            y,
            button,
            source,
            delivery,
        } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::PointerReleased {
                x: local_x,
                y: local_y,
                button: *button,
                source: source.clone(),
                delivery: *delivery,
            })
        }
        // The delta is a distance in notches or pixels, not a point in the space this maps out of. Only where the wheel turned moves with the subtree.
        Event::Scrolled {
            delta,
            x,
            y,
            delivery,
        } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::Scrolled {
                delta: delta.clone(),
                x: local_x,
                y: local_y,
                delivery: *delivery,
            })
        }
        Event::ScrollEnded { x, y } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::ScrollEnded {
                x: local_x,
                y: local_y,
            })
        }
        Event::DragOver { x, y, offer } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::DragOver {
                x: local_x,
                y: local_y,
                offer: offer.clone(),
            })
        }
        Event::Dropped { x, y, data } => {
            let (local_x, local_y) = apply(*x, *y);
            Some(Event::Dropped {
                x: local_x,
                y: local_y,
                data: data.clone(),
            })
        }
        _ => None,
    }
}

pub(crate) fn offset_pointer(event: &Event, dx: f64, dy: f64) -> Option<Event> {
    transform_pointer(event, Transform::translate(dx as f32, dy as f32))
}

/// Hands `event` to `deliver` as an edge cut at `rect` lets it through to what lies inside.
///
/// A press, the wheel or a drop outside the cut never arrives, so nothing cut away takes what lands on whatever is drawn there instead. A move, a release or a drag hovering outside arrives covered, as a container broadcasts them: a gesture armed inside keeps following the pointer and ends where it is let go (pointer capture), and a box hovered inside hears the pointer go, while nothing cut away reads the move as hover. Every other event passes untouched.
pub(crate) fn through_cut(
    event: &Event,
    rect: Rect,
    deliver: impl FnOnce(&Event) -> EventResult,
) -> EventResult {
    let outside = event
        .point()
        .is_some_and(|(x, y)| !rect.contains(x as f32, y as f32));
    if !outside {
        return deliver(event);
    }
    match event {
        Event::PointerMoved { .. } | Event::PointerReleased { .. } | Event::DragOver { .. } => {
            covered(|| deliver(event))
        }
        // Whichever box the scroll was of carries it on, wherever the pointer went meanwhile.
        Event::ScrollEnded { .. } => deliver(event),
        _ => EventResult::Ignored,
    }
}

pub(crate) fn dispatch_container_event(
    children: &mut TrackedChildren,
    event: &Event,
) -> EventResult {
    let _dispatching = crate::disposal::dispatching();
    let _pointing = input_region::dispatching();
    crate::focus::deliver(event, || dispatch_to_container(children, event))
}

fn dispatch_to_container(children: &mut TrackedChildren, event: &Event) -> EventResult {
    // Moves and releases broadcast to every child regardless of position, so a widget that armed a press inside its bounds still gets the release once the pointer has left (pointer capture). Each handler is guarded by its own armed state, so this never double-fires. Hit-testing below applies to presses and the wheel.
    if matches!(
        event,
        Event::PointerMoved { .. } | Event::PointerReleased { .. } | Event::DragOver { .. }
    ) {
        // The others still get the move too, for gestures already running, but under the occlusion mark.
        let stacking = Stacking::of(children);
        let point = event.point().map(|(x, y)| (x as f32, y as f32));
        let reaching = point.and_then(|(x, y)| reaching(children, &stacking, x, y));
        let over =
            point.and_then(|(x, y)| stacking.top_down().find(|&i| covers(&children[i], x, y)));
        let mut any_handled = false;
        for (i, child) in children.iter().enumerate() {
            let covered = match reaching {
                Some(reach) => reach != i,
                None => over.is_some_and(|top| stacking.rank(top) > stacking.rank(i)),
            };
            let _covered = covered.then(occlude);
            let mark = pointer_trace::mark(event);
            if child.deliver(event) == EventResult::Handled {
                any_handled = true;
            }
            mark.landed_if(child.node(), || {
                let over_itself = reaching == Some(i)
                    || mark.is_passed()
                    || point.is_some_and(|(x, y)| covers(child, x, y));
                over_itself && !pointer_occluded()
            });
        }
        return if any_handled {
            EventResult::Handled
        } else {
            EventResult::Ignored
        };
    }
    let point = event
        .point()
        .filter(|_| !matches!(event, Event::ScrollEnded { .. }));
    let Some((x, y)) = point.map(|(x, y)| (x as f32, y as f32)) else {
        return dispatch_to_children(children, event);
    };
    let stacking = Stacking::of(children);
    // A press only: the wheel stays with the pane a grab area lies over, or the pane would stop scrolling at its edge.
    let reached = match event {
        Event::PointerPressed { .. } => reaching(children, &stacking, x, y),
        _ => None,
    };
    if let Some(reach) = reached {
        let mark = pointer_trace::mark(event);
        if children[reach].deliver(event) == EventResult::Handled {
            mark.landed(children[reach].node());
            return EventResult::Handled;
        }
        mark.passed_through();
    }
    // Back to front, the order they are painted in: where two children overlap, the one on top takes the event whether or not it wants it. Falling sideways to a covered sibling is what made a wheel over a floating panel zoom the pane underneath.
    for i in stacking.top_down() {
        let child = &mut children[i];
        let mark = pointer_trace::mark(event);
        // Offered even when its box misses the point: an absolutely placed descendant is painted, and pressed, outside it.
        let result = if reached == Some(i) {
            EventResult::Ignored
        } else {
            child.deliver(event)
        };
        if result == EventResult::Handled || covers(child, x, y) {
            mark.landed(child.node());
            return result;
        }
        mark.passed_through();
    }
    EventResult::Ignored
}

/// The topmost child that is, or holds, a box the point finds by its grown target alone: it is offered the point before its siblings, however they are stacked, since none of them takes it with a laid rect of its own. See [`input_region::Grown`].
fn reaching(children: &TrackedChildren, stacking: &Stacking, x: f32, y: f32) -> Option<usize> {
    let grown = input_region::grown_around(children.first()?.node(), (x, y));
    stacking
        .top_down()
        .find(|&i| grown.holds(children[i].node()))
}

/// The order a container's children stack in, which is the order the pointer meets them in from the top: see [`stacking_order`](crate::layout_item::stacking_order).
enum Stacking {
    Given(usize),
    Restacked(Vec<usize>),
}

impl Stacking {
    fn of(children: &TrackedChildren) -> Self {
        match crate::layout_item::stacking_order(children) {
            Some(order) => Self::Restacked(order),
            None => Self::Given(children.len()),
        }
    }

    /// The children's indices, topmost first.
    fn top_down(&self) -> Box<dyn Iterator<Item = usize> + '_> {
        match self {
            Self::Given(count) => Box::new((0..*count).rev()),
            Self::Restacked(order) => Box::new(order.iter().rev().copied()),
        }
    }

    /// How high child `index` stands: the higher, the nearer the top.
    fn rank(&self, index: usize) -> usize {
        match self {
            Self::Given(_) => index,
            Self::Restacked(order) => order.iter().position(|&i| i == index).unwrap_or(index),
        }
    }
}

/// Whether a box among `children` takes the point `(x, y)` from what lies under them, which is where a walk of the tree stops whether or not the box answered.
pub(crate) fn covered_by(children: &TrackedChildren, x: f32, y: f32) -> bool {
    children.iter().any(|child| covers(child, x, y))
}

fn covers(child: &Child, x: f32, y: f32) -> bool {
    child.rect.as_ref().is_some_and(|rect| {
        input_region::covers(
            child.node(),
            rect.get(),
            || child.item.borrow().occludes(),
            x,
            y,
        )
    })
}

fn dispatch_to_children(children: &mut TrackedChildren, event: &Event) -> EventResult {
    for child in children.iter_mut() {
        if child.deliver(event) == EventResult::Handled {
            return EventResult::Handled;
        }
    }
    EventResult::Ignored
}

#[cfg(test)]
#[path = "pointer.test.rs"]
mod tests;
