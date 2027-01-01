//! The drag gesture: arming on a press, reporting each move, and deciding who owns the stroke.

use std::cell::Cell;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::NodeId;
use platform_core::{Event, ModifiersState, PointerButton};
use reactive_core::{SurfaceHandle, TransactionGesture};
use ui_tree::EventResult;

use crate::edge_scroll::{EdgeScroll, ScrollEdge};
use crate::pointer::PointerButtons;
use crate::{Axis, KeptHandler};

/// What armed a drag: the button pressed, what was held down at that moment, and where it landed.
///
/// Frozen at the press, and that is the whole of it. [`modifiers`](crate::modifiers) answers what is held *now*, so a mode read from it mid-stroke would change under a hand that let go of Shift — turning an orbit into a pan halfway through. A gesture chooses what it is once, when it starts, and is measured from there.
///
/// The place is part of it for the same reason. A drag is reported from where it starts moving — past its [threshold](crate::StyledContainer::drag_threshold), not back at the press — so a widget that has to take hold of what is under the press point, rather than under the pointer once it has slid off it, reads it here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragStart {
    /// The pointer button that armed the drag.
    pub button: PointerButton,
    /// The keyboard modifiers held when the drag armed.
    pub modifiers: ModifiersState,
    /// Where the press landed, in the box's own coordinates: the space [`on_drag`](crate::StyledContainer::on_drag) reports in.
    pub at: (f32, f32),
    /// Where the press landed, in the coordinates the box itself is laid out in — the surface's, for a box not inside a scrolled or transformed one — as the pointer event that armed it carried them.
    pub at_surface: (f32, f32),
}

reactive_core::dropless_thread_local! {
    /// What armed the drag whose callback is currently running, and how far it has traveled. Ambient rather than a callback parameter for the reason [`PointerButtons`] gives: widening `on_drag` would make the whole catalog pay for a question two widgets ask.
    static ACTIVE: Cell<Option<(DragStart, f32)>> = const { Cell::new(None) };
    /// Whether the press being dispatched right now has already armed a drag somewhere below. See [`claimed`].
    static CLAIMED: Cell<bool> = const { Cell::new(false) };
    static LIVE: released Vec<Live> = const { Vec::new() };
    static NEXT_LIVE: Cell<u64> = const { Cell::new(0) };
}

/// Begins a drag's gesture on its transaction, with the value type erased so a box is not generic over what it edits: `None` once the transaction is gone.
pub(crate) type BeginGesture = Rc<dyn Fn() -> Option<TransactionGesture>>;

/// A drag that can still be given up from outside the tree, or a stroke [held](HoldStroke) past the box that started it.
struct Live {
    id: u64,
    // The surface whose events may cancel it: Escape or a press on one window says nothing about a stroke in another.
    surface: Option<SurfaceHandle>,
    button: PointerButton,
    cancel: KeptHandler,
    /// What a held stroke is told of the pointer: `None` for a box's own drag, which hears the pointer through the tree.
    follow: Option<Rc<dyn Fn(StrokeEvent)>>,
}

/// What a [held stroke](HoldStroke) hears of the pointer that carries it, in surface coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrokeEvent {
    /// The pointer is here now: it moved, or what is under it did, scrolled by the stroke itself.
    Moved((f32, f32)),
    /// Let go: the stroke is over, and it hears nothing more.
    Released((f32, f32)),
    /// Escape, another button or the window losing focus ended it: it hears nothing more.
    Canceled,
}

/// A stroke that keeps hearing the pointer for as long as this is kept, whatever box started it: dropping it lets the stroke go without telling it anything.
#[must_use = "dropping it lets the stroke go"]
pub struct HeldStroke {
    id: u64,
    scroll: Option<Rc<EdgeScroll>>,
}

impl HeldStroke {
    /// Scrolls what the stroke may from the pointer at `at`, for one held before the pointer moves, or whose surroundings changed under it.
    pub(crate) fn scroll_from(&self, at: (f32, f32)) {
        if let Some(scroll) = &self.scroll {
            scroll.follow(at);
        }
    }
}

impl Drop for HeldStroke {
    fn drop(&mut self) {
        let id = self.id;
        LIVE.with(|l| l.borrow_mut().retain(|live| live.id != id));
    }
}

/// Holds the stroke a pointer is drawing on the active surface: whoever holds it hears each move and the release ahead of the tree, and the cancel that Escape, another button or the window losing focus make, until one of those ends it or what holding it answers is dropped.
///
/// It lets a stroke outlive the box it began on: a row of a list that builds only the rows on screen is dropped once it scrolls away, and a stroke heard through it would go with it. [`scrolling`](Self::scrolling) makes it scroll what it is held near the edge of, which is how it gets that far.
///
/// ```ignore
/// // From the press of a cell, choosing every cell from it to the pointer, wherever that goes.
/// let stroke = HoldStroke::of(PointerButton::Primary)
///     .scrolling(ScrollEdge::Past, move || vec![rows])
///     .hold(move |heard| match heard {
///         StrokeEvent::Moved(at) => choose_to(at),
///         StrokeEvent::Released(_) => done(),
///         StrokeEvent::Canceled => put_back(),
///     });
/// ```
pub struct HoldStroke {
    button: PointerButton,
    confined: Option<Confine>,
    scrolling: Option<(ScrollEdge, Boxes)>,
    along: Option<Axis>,
}

type Confine = Rc<dyn Fn((f32, f32)) -> (f32, f32)>;
type Boxes = Box<dyn Fn() -> Vec<NodeId>>;

impl HoldStroke {
    /// The stroke `button` is drawing.
    pub fn of(button: PointerButton) -> Self {
        Self {
            button,
            confined: None,
            scrolling: None,
            along: None,
        }
    }

    /// Has the pointer count as standing where `confined` puts it: on the line or inside the box what is dragged keeps to.
    pub fn confined(self, confined: impl Fn((f32, f32)) -> (f32, f32) + 'static) -> Self {
        Self {
            confined: Some(Rc::new(confined)),
            ..self
        }
    }

    /// Scrolls the scroll areas holding the boxes `held` answers, those of the first asked first and the innermost of each before those around it, while the stroke is held at an `edge` of one, telling it where the pointer is as what is under it moves.
    pub fn scrolling(self, edge: ScrollEdge, held: impl Fn() -> Vec<NodeId> + 'static) -> Self {
        Self {
            scrolling: Some((edge, Box::new(held))),
            ..self
        }
    }

    /// Scrolls along `axis` only, where it is [told to scroll](Self::scrolling): what is dragged along a row at the top of a view moves nothing down it.
    pub fn along(self, axis: Axis) -> Self {
        Self {
            along: Some(axis),
            ..self
        }
    }

    /// Holds it from now on, telling `follow` what becomes of it.
    pub fn hold(self, follow: impl Fn(StrokeEvent) + 'static) -> HeldStroke {
        let confined = self.confined.unwrap_or_else(|| Rc::new(|at| at));
        let follow: Rc<dyn Fn(StrokeEvent)> = Rc::new(follow);
        let at = Rc::new(Cell::new((0.0, 0.0)));
        let scroll = self.scrolling.map(|(edge, held)| {
            let (follow, at) = (Rc::clone(&follow), Rc::clone(&at));
            EdgeScroll::new(edge, self.along, held, move || {
                follow(StrokeEvent::Moved(at.get()))
            })
        });
        let heard: Rc<dyn Fn(StrokeEvent)> = {
            let scroll = scroll.clone();
            Rc::new(move |heard| {
                let scroll = scroll.as_ref();
                let heard = match heard {
                    StrokeEvent::Moved(to) => {
                        at.set(confined(to));
                        StrokeEvent::Moved(at.get())
                    }
                    StrokeEvent::Released(to) => {
                        let _ = scroll.map(|scroll| scroll.stop());
                        StrokeEvent::Released(confined(to))
                    }
                    StrokeEvent::Canceled => {
                        let _ = scroll.map(|scroll| scroll.stop());
                        StrokeEvent::Canceled
                    }
                };
                follow(heard);
                if let (Some(scroll), StrokeEvent::Moved(at)) = (scroll, heard) {
                    scroll.follow(at);
                }
            })
        };
        let id = next_live();
        let cancel = {
            let heard = Rc::clone(&heard);
            KeptHandler::from(move || heard(StrokeEvent::Canceled))
        };
        LIVE.with(|l| {
            l.borrow_mut().push(Live {
                id,
                surface: reactive_core::current_surface(),
                button: self.button,
                cancel,
                follow: Some(heard),
            })
        });
        HeldStroke { id, scroll }
    }
}

/// Tells the held strokes on the active surface what `event` says of their pointer, before anything else sees it: a move, the release of the button that holds one, or the window losing focus, which cancels them.
pub(crate) fn follow_held(event: &Event) {
    let surface = reactive_core::current_surface();
    let (told, heard): (Vec<Rc<dyn Fn(StrokeEvent)>>, StrokeEvent) = match event {
        Event::PointerMoved { x, y, .. } => (
            LIVE.with(|l| {
                l.borrow()
                    .iter()
                    .filter(|live| live.surface == surface)
                    .filter_map(|live| live.follow.clone())
                    .collect()
            }),
            StrokeEvent::Moved((*x as f32, *y as f32)),
        ),
        Event::PointerReleased { x, y, button, .. } => (
            take_held(|live| live.surface == surface && live.button == *button),
            StrokeEvent::Released((*x as f32, *y as f32)),
        ),
        Event::FocusChanged { is_focused: false } => (
            take_held(|live| live.surface == surface),
            StrokeEvent::Canceled,
        ),
        _ => return,
    };
    for follow in told {
        follow(heard);
    }
}

/// Whether a finger draws a stroke that is [held](HoldStroke), and so belongs to what holds it: it scrolls nothing under it, where the same finger would otherwise.
pub fn finger_holds_stroke() -> bool {
    crate::pointer::pointer_is_finger()
        && LIVE.with(|l| l.borrow().iter().any(|live| live.follow.is_some()))
}

/// Withdraws the held strokes `which` picks, handing back what each is told through.
fn take_held(which: impl Fn(&Live) -> bool) -> Vec<Rc<dyn Fn(StrokeEvent)>> {
    LIVE.with(|l| {
        let mut taken = Vec::new();
        l.borrow_mut()
            .retain(|live| match (&live.follow, which(live)) {
                (Some(follow), true) => {
                    taken.push(Rc::clone(follow));
                    false
                }
                _ => true,
            });
        taken
    })
}

fn next_live() -> u64 {
    NEXT_LIVE.with(|n| {
        n.set(n.get() + 1);
        n.get()
    })
}

/// Cancels the most recently started drag on the active surface that can be given up: what it changed goes back and its `on_drag_cancel` runs. What Escape does before anything else sees it.
pub(crate) fn cancel_live() -> bool {
    cancel_latest_here(|_| true)
}

/// Cancels the most recent such drag on the active surface when `button` is not the one holding it — the modal-operator abort, a second button pressed mid-stroke.
pub(crate) fn cancel_live_by(button: &PointerButton) -> bool {
    cancel_latest_here(|live| live.button != *button)
}

fn cancel_latest_here(cancels: impl FnOnce(&Live) -> bool) -> bool {
    let surface = reactive_core::current_surface();
    let live = LIVE.with(|l| {
        let mut l = l.borrow_mut();
        let latest = l.iter().rposition(|live| live.surface == surface)?;
        cancels(&l[latest]).then(|| l.remove(latest))
    });
    let Some(live) = live else {
        return false;
    };
    live.cancel.run();
    true
}

/// A drag that can be given up, for as long as it is undecided.
struct Stroke {
    id: u64,
    gesture: Rc<Cell<Option<TransactionGesture>>>,
    canceled: Rc<Cell<bool>>,
    cancel: KeptHandler,
}

impl Drop for Stroke {
    fn drop(&mut self) {
        let id = self.id;
        LIVE.with(|l| l.borrow_mut().retain(|live| live.id != id));
        if let Some(gesture) = self.gesture.take() {
            gesture.revert();
        }
    }
}

/// Marks the press being dispatched as claimed by a drag. Called by every gesture that arms one.
pub(crate) fn claim() {
    CLAIMED.with(|c| c.set(true));
}

/// Runs `dispatch` over the children and reports whether one of them armed a drag on this press.
///
/// **The innermost drag owns the stroke.** A tab that reorders sits in a strip that moves the window, and a slider sits in a card that can be dragged around; with both armed, one press runs two gestures and the answer is whichever one the eye notices first. The parent asks this and stands its own down — it is the same rule the pointer already follows for hit-testing, said for gestures.
pub(crate) fn claimed<R>(dispatch: impl FnOnce() -> R) -> (R, bool) {
    let outer = CLAIMED.with(|c| c.replace(false));
    let answer = dispatch();
    let claimed = CLAIMED.with(|c| c.replace(outer || c.get()));
    (answer, claimed)
}

/// What armed the drag whose callback is running, or `None` outside one.
///
/// The button-and-modifier half of mode dispatch: a viewport reads this once and knows whether this stroke is an orbit, a pan or a dolly — without every drag callback in the catalog growing a parameter for it.
pub fn drag_start() -> Option<DragStart> {
    ACTIVE.with(|a| a.get()).map(|(start, _)| start)
}

/// How far the drag whose callback is running has been from its press point, at its furthest.
///
/// The number a click-versus-drag decision is read against when the widget wants to make it itself rather than hand it to [`DragGesture`'s threshold](crate::StyledContainer::drag_threshold).
pub fn drag_travel() -> f32 {
    ACTIVE.with(|a| a.get()).map_or(0.0, |(_, travel)| travel)
}

/// Which way a drag is allowed to travel.
///
/// **A gesture with one meaning should not report two numbers.** A strip of tabs is reordered along its own axis and a slider has only one; without this each of them takes the pointer's other coordinate and throws it away, which is the same arithmetic written once per widget — and the ones that forget let what they are dragging wander off the line it lives on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragAxis {
    #[default]
    /// Both coordinates are reported as they are.
    Free,
    /// Only the horizontal coordinate is reported.
    Horizontal,
    /// Only the vertical coordinate is reported.
    Vertical,
}

/// A drag gesture any container can opt into: reports the pointer position on a press inside its bounds and on every move until release. Because pointer events are broadcast to every widget, a drag keeps receiving moves even after the pointer leaves the widget's bounds — no explicit pointer capture is needed. Coordinates are reported *local to the widget* (relative to its rect origin), so a slider maps `x / width` to a value regardless of where the widget sits; they can go negative or exceed the size once the pointer leaves the bounds.
pub(crate) struct DragGesture {
    on_drag: Option<KeptHandler<fn(f32, f32)>>,
    on_drag_end: Option<KeptHandler<fn(f32, f32)>>,
    /// Which buttons may start it. The primary one alone by default, which is every slider and splitter in the catalog; a viewport widens it, because a modeler pans with the button the OS calls secondary.
    arms: PointerButtons,
    /// Where the press landed (widget-local) and what armed it, for as long as the gesture is live.
    origin: Option<((f32, f32), DragStart)>,
    /// How far the pointer must travel before this counts as a drag at all.
    ///
    /// `0.0` (the default) reports from the press, which is what a slider wants: pressing the track *is* setting the value, and waiting for movement would make the first click do nothing. A viewport wants the other reading, where a press that never traveled was a click on whatever sits under it. Both are legitimate, so it is the caller's to say — and the widget that says nothing keeps what it always had.
    threshold: Option<Rc<dyn Fn() -> f32>>,
    /// The furthest the pointer has been from the press.
    travel: f32,
    /// Whether the threshold has been cleared, so the callbacks are running.
    started: bool,
    /// The last position the drag reported, so an end with no event of its own still knows where it got to.
    last: (f32, f32),
    /// Which way it may travel. The other coordinate is reported as it was at the press, so a widget on a line stays on it.
    axis: Option<Rc<dyn Fn() -> DragAxis>>,
    /// The box the reported point is kept inside, **in the widget's own coordinates**, or `None` for a drag that may be reported anywhere the pointer goes.
    ///
    /// A drag keeps receiving moves after the pointer leaves the widget — that is what makes a slider still track when the hand overshoots — and the same broadcast is what lets a pointer that left the window report a position no layout could ever produce. Bounding it is the caller saying where the answer is allowed to be, once, instead of clamping it at every use.
    within: Option<Box<dyn Fn() -> Option<Rect>>>,
    /// Begins the gesture decided when the drag ends: the release commits it, and Escape, another button, a lost focus or the box going away revert it.
    transaction: Option<BeginGesture>,
    on_cancel: Option<KeptHandler>,
    /// Present while a drag with a transaction, or with something to hear it canceled, runs. Dropping it undecided puts back what the drag changed, as a box taken away mid-stroke cannot hear the release that would have confirmed it.
    stroke: Option<Stroke>,
}

impl Default for DragGesture {
    fn default() -> Self {
        Self {
            on_drag: None,
            on_drag_end: None,
            arms: PointerButtons {
                primary: true,
                ..PointerButtons::default()
            },
            origin: None,
            threshold: None,
            travel: 0.0,
            started: false,
            last: (0.0, 0.0),
            axis: None,
            within: None,
            transaction: None,
            on_cancel: None,
            stroke: None,
        }
    }
}

impl DragGesture {
    pub(crate) fn set(&mut self, on_drag: KeptHandler<fn(f32, f32)>) {
        self.on_drag = Some(on_drag);
    }

    pub(crate) fn set_end(&mut self, on_drag_end: KeptHandler<fn(f32, f32)>) {
        self.on_drag_end = Some(on_drag_end);
    }

    pub(crate) fn arm_with(&mut self, button: &PointerButton) {
        self.arms = self.arms.with(button);
    }

    /// Whether `button` may start this drag.
    pub(crate) fn arms(&self, button: &PointerButton) -> bool {
        self.arms.holds(button)
    }

    pub(crate) fn is_set(&self) -> bool {
        self.on_drag.is_some() || self.on_drag_end.is_some()
    }

    pub(crate) fn lock_to(&mut self, axis: Rc<dyn Fn() -> DragAxis>) {
        self.axis = Some(axis);
    }

    pub(crate) fn keep_within(&mut self, within: impl Fn() -> Option<Rect> + 'static) {
        self.within = Some(Box::new(within));
    }

    pub(crate) fn transact(&mut self, transaction: BeginGesture) {
        self.transaction = Some(transaction);
    }

    pub(crate) fn set_cancel(&mut self, on_cancel: KeptHandler) {
        self.on_cancel = Some(on_cancel);
    }

    /// Begins the gesture on the transaction as the drag starts, before its first report previews into it.
    fn open(&mut self, button: PointerButton) {
        let gesture = self.transaction.as_ref().and_then(|begin| begin());
        if gesture.is_none() && self.on_cancel.is_none() {
            return;
        }
        let gesture = Rc::new(Cell::new(gesture));
        let canceled = Rc::new(Cell::new(false));
        let cancel = {
            let (gesture, canceled) = (Rc::clone(&gesture), Rc::clone(&canceled));
            let on_cancel = self.on_cancel.clone();
            KeptHandler::from(move || {
                if canceled.replace(true) {
                    return;
                }
                if let Some(gesture) = gesture.take() {
                    gesture.revert();
                }
                if let Some(on_cancel) = &on_cancel {
                    on_cancel.run();
                }
            })
        };
        let id = next_live();
        LIVE.with(|l| {
            l.borrow_mut().push(Live {
                id,
                surface: reactive_core::current_surface(),
                button,
                cancel: cancel.clone(),
                follow: None,
            })
        });
        self.stroke = Some(Stroke {
            id,
            gesture,
            canceled,
            cancel,
        });
    }

    /// Forgets a stroke that was canceled from outside, answering whether there was one — so the box can drop the tap that the same press armed.
    pub(crate) fn settle(&mut self) -> bool {
        if !self.stroke.as_ref().is_some_and(|s| s.canceled.get()) {
            return false;
        }
        self.stroke = None;
        self.origin = None;
        self.started = false;
        true
    }

    /// Ends the drag without a release: canceled where it can be, ended where it got to where it cannot.
    pub(crate) fn abort(&mut self) {
        match self.stroke.as_ref().map(|s| s.cancel.clone()) {
            Some(cancel) => {
                cancel.run();
                self.settle();
            }
            None => {
                self.end(None);
            }
        }
    }

    /// The point as the callbacks are told it: on the axis it is allowed to travel, and inside the box it is allowed to be. Applied once, here, so every reader of `on_drag`, `on_drag_end` and the travel measured against the threshold sees the same answer.
    fn held(&self, local: (f32, f32)) -> (f32, f32) {
        let start = self.origin.map(|(at, _)| at).unwrap_or(local);
        let (x, y) = match self.axis.as_ref().map_or(DragAxis::Free, |axis| axis()) {
            DragAxis::Free => local,
            DragAxis::Horizontal => (local.0, start.1),
            DragAxis::Vertical => (start.0, local.1),
        };
        match self.within.as_ref().and_then(|within| within()) {
            Some(bounds) => (
                x.clamp(bounds.x, bounds.x + bounds.width),
                y.clamp(bounds.y, bounds.y + bounds.height),
            ),
            None => (x, y),
        }
    }

    pub(crate) fn set_threshold(&mut self, px: Rc<dyn Fn() -> f32>) {
        self.threshold = Some(px);
    }

    fn threshold(&self) -> f32 {
        self.threshold.as_ref().map_or(0.0, |px| px())
    }

    /// Whether the gesture has cleared its threshold and is reporting. A widget with both a tap and a thresholded drag uses this to drop the tap once the stroke has committed to being a drag.
    pub(crate) fn has_started(&self) -> bool {
        self.started
    }

    pub(crate) fn has_threshold(&self) -> bool {
        self.threshold() > 0.0
    }

    /// A press inside `hit` with a button this gesture arms starts the drag and reports the press point, local to `rect`. Returns `Handled` when it starts, so the press is consumed (as with a tap). `hit` is `rect` unless the box grew its hit area past its laid-out one, so a press in that outset reports a point outside the box.
    ///
    /// With a threshold set, the press *arms* the gesture without reporting: nothing has traveled yet, so nothing has been dragged.
    pub(crate) fn press(&mut self, event: &Event, rect: Rect, hit: Rect) -> EventResult {
        self.settle();
        if let Event::PointerPressed { x, y, button, .. } = event
            && self.arms(button)
            && hit.contains(*x as f32, *y as f32)
        {
            let local = (*x as f32 - rect.x, *y as f32 - rect.y);
            self.origin = Some((
                local,
                DragStart {
                    button: *button,
                    modifiers: crate::keyboard::modifiers(),
                    at: local,
                    at_surface: (*x as f32, *y as f32),
                },
            ));
            self.travel = 0.0;
            self.started = !self.has_threshold();
            // Before anything else runs, so whatever contains this box can ask whether the stroke was already spoken for.
            claim();
            if self.started {
                self.open(*button);
                self.report(local.0, local.1);
            }
            return EventResult::Handled;
        }
        EventResult::Ignored
    }

    /// While a drag is active, reports each move (local to `rect`). Returns `Handled` so it is consumed — and `Ignored` while the gesture is armed but has not traveled far enough to be a drag yet.
    pub(crate) fn moved(&mut self, event: &Event, rect: Rect) -> EventResult {
        self.settle();
        let (Some((press, start)), Event::PointerMoved { x, y, .. }) = (self.origin, event) else {
            return EventResult::Ignored;
        };
        let local = (*x as f32 - rect.x, *y as f32 - rect.y);
        let (dx, dy) = (local.0 - press.0, local.1 - press.1);
        self.travel = self.travel.max(dx.hypot(dy));
        if !self.started && self.travel > self.threshold() {
            // The drag begins here, not back at the press: reporting the press point retroactively would jump the dragged thing by the slop distance the moment it started moving.
            self.started = true;
            self.open(start.button);
        }
        if !self.started {
            return EventResult::Ignored;
        }
        self.report(local.0, local.1);
        EventResult::Handled
    }

    fn report(&mut self, x: f32, y: f32) {
        // At the one place every report goes through, so `on_drag_end` and a `last` read after a stroke that left the window answer the same as the moves did.
        let (x, y) = self.held((x, y));
        self.last = (x, y);
        let Some((_, start)) = self.origin else {
            return;
        };
        if let Some(cb) = &self.on_drag {
            in_drag(start, self.travel, || cb.run(x, y));
        }
    }

    /// Ends the drag (on release, or when the pointer leaves the window) and fires `on_drag_end` with where it finished. Returns whether one was active, so the caller can consume the release that ended it.
    ///
    /// `at` is the release position when the caller has one. The fallback matters: a drag also ends on `CursorLeft`, and on a child consuming the release, neither of which carries a position — reporting the last place the drag actually reached is the only answer that is true in all three cases. A gesture that never cleared its threshold ends silently and answers `false`: nothing was dragged, so the release belongs to whatever else the widget arms — which is how a click and a drag on one button stop being ambiguous.
    pub(crate) fn end(&mut self, at: Option<(f32, f32)>) -> bool {
        self.settle();
        // Held before the origin goes: the axis is measured from where the press was.
        let landed = at.map(|at| self.held(at));
        let Some((_, start)) = self.origin.take() else {
            return false;
        };
        let was_dragging = std::mem::take(&mut self.started);
        if was_dragging {
            let (x, y) = landed.unwrap_or(self.last);
            self.last = (x, y);
            if let Some(cb) = &self.on_drag_end {
                in_drag(start, self.travel, || cb.run(x, y));
            }
        }
        // After `on_drag_end`, so a final preview made at the release position is part of what is committed.
        if let Some(stroke) = self.stroke.take() {
            let gesture = stroke.gesture.take();
            drop(stroke);
            if let Some(gesture) = gesture {
                gesture.commit();
            }
        }
        was_dragging
    }
}

/// Runs `f` with [`drag_start`] and [`drag_travel`] answering for this gesture. The previous value is put back rather than cleared, so a drag callback that builds a widget which drags in turn does not blank the outer.
fn in_drag<R>(start: DragStart, travel: f32, f: impl FnOnce() -> R) -> R {
    let outer = ACTIVE.with(|a| a.replace(Some((start, travel))));
    let out = f();
    ACTIVE.with(|a| a.set(outer));
    out
}

#[cfg(test)]
#[path = "drag.test.rs"]
mod tests;
