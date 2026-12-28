//! Priority routing for overlays of what the pointer, the wheel and a drag from anywhere do: modals, dropdowns, toasts.
//!
//! Overlays paint on top (their draw commands are hoisted to the end at compose time, see `segment.rs`), but event dispatch is an in-tree, document-order `on_event` walk. An overlay declared deep in the tree would therefore be reached *late* in the walk — background content earlier in document order would hit-test the same point first and steal the click, and nothing would stop a press from reaching the content *behind* a modal.
//!
//! This registry closes that gap by mirroring the compose-time hoist in the event layer: an [`Overlay`] registers an [`OverlaySink`], and the top-level dispatcher ([`ComponentList::on_event`]) consults the registry *before* walking the tree. An event with a [point](Event::point) that falls inside an overlay's content is dispatched to that overlay (topmost first) and consumed — so the tree walk never runs for it and the content behind is blocked. The wheel and a file dragged over the window are routed the same way, by the point they are over, so the page behind a modal neither scrolls nor takes the file. A press outside every overlay falls through to the tree as before, so a scrim that fills the viewport reads as a modal (blocks everything) while a small toast blocks only clicks that actually land on it — the content rect is the coarse barrier.
//!
//! Click-through: an overlay may opt out of blocking ([`OverlaySink::blocking`] = false). Then, even for a point inside its content rect, the event is consumed only when one of its children actually handles it; otherwise it falls through to the overlays/tree behind. This is how a full-viewport toast or tooltip layer stays non-modal — clicks on its transparent area reach the page, only its visible panel captures.
//!
//! Capture: the overlay that handles a press captures the gesture, so the following moves/releases route to it regardless of where the pointer travels (a drag started in an overlay keeps tracking after the pointer leaves the overlay's box), until the release. A press no overlay took captures the gesture for the tree the same way, so an overlay that opens under a pointer still held down — a menu a long press opened — does not take the release from the box that was pressed.
//!
//! Passed on: a box that opens an overlay as the mouse goes down hands it the rest of that press ([`pass_press_on`]). The overlay then hears the moves, and letting go over it presses what is there, so one press, drag and release opens a menu and chooses from it. Let go where it opened from, or at once, the press only opened it.

use std::rc::Rc;
use std::time::Duration;

use geometry_core::Rect;
use platform_core::{Event, PointerButton, PointerSource};
use web_time::Instant;

use crate::component::EventResult;

/// An overlay's hook into priority pointer routing. Implemented in `ui-core` by the `overlay` widget.
pub trait OverlaySink {
    /// The overlay content's current bounds, used as the hit-test barrier. A full-viewport scrim returns the whole viewport (modal); a corner toast or an anchored dropdown returns just its box (blocks only clicks on itself).
    fn content_rect(&self) -> Rect;
    /// Routes a positioned pointer event into the overlay's own children (same path its in-tree `on_event` would take for non-pointer events). Returns `Handled` when a child consumed it.
    fn dispatch(&self, event: &Event) -> EventResult;
    /// Whether the overlay swallows every pointer event inside its [`content_rect`](Self::content_rect) (a modal, the default) or only those a child actually handled (a click-through toast/tooltip layer, so clicks on its transparent area fall through to the content behind).
    fn blocking(&self) -> bool {
        true
    }
    /// Whether `(x, y)` lands on the overlay at all. Inside its [`content_rect`](Self::content_rect) by default; a layer fixed over the page answers only over its own boxes, which one rect cannot say.
    fn hits(&self, x: f32, y: f32) -> bool {
        self.content_rect().contains(x, y)
    }
    /// Whether this is a layer fixed over the page rather than an overlay. Every overlay is drawn over every layer, so every overlay is hit-tested first, whatever order the two were registered in.
    fn fixed(&self) -> bool {
        false
    }
    /// The boxes the overlay draws over the page now, in surface coordinates, looking through any that fills the whole surface, such as a scrim, to the panels standing on it; none while it takes no input, as it does playing its exit. What something else drawn over the surface keeps clear of.
    fn drawn_boxes(&self) -> Vec<Rect>;
}

reactive_core::surface_local! {
    /// A per-surface overlay registry: the modals/toasts/tooltips registered for priority pointer routing on this surface. The runner activates each surface's [`OverlayContext`] around its build/event/frame.
    slot OVERLAYS: OverlayRegistry = OverlayRegistry::new();
    access with_overlays, with_overlays_ref;
    context OverlayContext;
}

struct OverlayRegistry {
    // In document order; the last entry is topmost, so hit-tested first.
    entries: Vec<(u64, Rc<dyn OverlaySink>)>,
    // Set on every press, cleared on release.
    captured: Option<Capture>,
    // Every overlay the last move was dispatched to, so the next one that is not tells it the pointer left.
    under_pointer: Vec<u64>,
    // The same for the drag from this app or another that hovers the surface.
    under_drag: Vec<u64>,
    // When the mouse button held down now went down, and the id of the first overlay to open since.
    pressed_at: Option<(Instant, u64)>,
    // Where the press under way opened an overlay from, once it was passed on to it.
    passed_from: Option<Rect>,
    next_id: u64,
}

/// How long a press passed on is held before letting it go presses what it is over: let go sooner it was a click, which only opened the overlay.
const HELD: Duration = Duration::from_millis(300);

/// Who a pointer gesture under way belongs to, from its press until its release.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Capture {
    /// The overlay with this id, which took the press.
    Overlay(u64),
    /// The tree, where a press no overlay took fell through.
    Tree,
}

impl OverlayRegistry {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            captured: None,
            under_pointer: Vec::new(),
            under_drag: Vec::new(),
            pressed_at: None,
            passed_from: None,
            next_id: 0,
        }
    }
}

/// Registers an overlay for priority pointer routing; returns an id to pass to [`unregister_overlay`] on drop. Newly registered overlays sit on top of earlier ones.
pub fn register_overlay(sink: Rc<dyn OverlaySink>) -> u64 {
    with_overlays(|r| {
        let id = r.next_id;
        r.next_id += 1;
        r.entries.push((id, sink));
        id
    })
}

/// Removes an overlay from the registry (call from the widget's `Drop`). Also releases the pointer capture if this overlay held it, so a modal dismissed mid-gesture does not leave a dangling capture.
pub fn unregister_overlay(id: u64) {
    with_overlays(|r| {
        r.entries.retain(|(entry_id, _)| *entry_id != id);
        r.under_pointer.retain(|reached| *reached != id);
        r.under_drag.retain(|reached| *reached != id);
        if r.captured == Some(Capture::Overlay(id)) {
            r.captured = None;
        }
    });
}

/// Routes an event with a [point](Event::point) to the overlay layer with priority over the main tree. Returns `Handled` when an overlay consumed the event (the caller then skips the tree walk, blocking content behind the overlay — but for a hover, the pointer's or a drag's ([`Event::leaving`]), which the tree still hears with everything in it covered, so a box hovered under the overlay hears it leave) and `Ignored` when it should fall through to the tree (no overlays, a gesture pressed in the tree, or a press outside every overlay). The wheel and a drag are offered where they are, whatever gesture is under way: a modal keeps the turns it does not scroll by and the files it does not take, a click-through overlay lets through what no child took, and a fixed layer, a part of the page, lets through the turns nothing in it scrolls by. Every other event returns `Ignored`, so keyboard and `CursorLeft` keep broadcasting through the tree.
///
/// A hover reaches only the overlays it lands on, where the tree broadcasts one to every box. So an overlay the previous one reached and this one does not is sent the event that says it [left](Event::leaving), which is how its hover settles once the pointer or the drag is off it.
pub fn dispatch_overlays(event: &Event) -> EventResult {
    // The tree walk carries either into every overlay's content, so nothing here has to be told twice.
    match event {
        Event::CursorLeft => with_overlays(|r| r.under_pointer.clear()),
        Event::DragLeft => with_overlays(|r| r.under_drag.clear()),
        _ => {}
    }
    // Asked before the snapshot below, which is not free: taking it for a key press cloned the whole registry to answer `Ignored`.
    let Some((x, y)) = event.point() else {
        return EventResult::Ignored;
    };
    // Snapshot and drop the borrow before dispatching: a handler may write signals whose deferred flush registers or unregisters an overlay, which would re-enter the borrow.
    let (entries, captured) = with_overlays_ref(|r| (r.entries.clone(), r.captured));
    let mut reached = Vec::new();
    let at = (x as f32, y as f32);
    let chosen = with_overlays(|r| match event {
        Event::PointerPressed { source, .. } => {
            r.passed_from = None;
            r.pressed_at = matches!(source, PointerSource::Mouse)
                .then(|| (reactive_core::event_time(), r.next_id));
            None
        }
        Event::PointerReleased { .. } => {
            let (since, opened) = r.pressed_at.take()?;
            let from = r.passed_from.take()?;
            let held = reactive_core::event_time().saturating_duration_since(since);
            (held >= HELD && !from.contains(at.0, at.1)).then_some(opened)
        }
        _ => None,
    });
    let passed = with_overlays_ref(|r| r.passed_from.is_some());
    let captured = captured.filter(|_| !passed);
    let result = route(&entries, captured, event, at, &mut reached);
    if let Some(opened) = chosen {
        let since = entries.partition_point(|(id, _)| *id < opened);
        press_where_let_go(&entries[since..], event);
    }
    match event {
        Event::PointerMoved { .. } => {
            leave_unreached(|r| &mut r.under_pointer, reached, &Event::CursorLeft)
        }
        Event::DragOver { .. } => leave_unreached(|r| &mut r.under_drag, reached, &Event::DragLeft),
        Event::Dropped { .. } => {
            leave_unreached(|r| &mut r.under_drag, reached, &Event::DragLeft);
            with_overlays(|r| r.under_drag.clear());
        }
        _ => {}
    }
    result
}

/// Passes the mouse press under way on to the overlays, for a box that opened one as it went down: they hear where the pointer goes from now on, and letting go over one that opened since presses what is there, unless it is let go over `from`, what the overlay was opened from, or at once. Nothing while no mouse button is down, so a box says so however it was pressed.
pub fn pass_press_on(from: Rect) {
    with_overlays(|r| {
        if r.pressed_at.is_some() {
            r.passed_from = Some(from);
        }
    });
}

/// Presses what is at the point a press passed on is let go at, in the topmost overlay there.
fn press_where_let_go(entries: &[(u64, Rc<dyn OverlaySink>)], released: &Event) {
    let Event::PointerReleased {
        x,
        y,
        source,
        delivery,
        ..
    } = released
    else {
        return;
    };
    let at = (*x as f32, *y as f32);
    let over = entries
        .iter()
        .rev()
        .find(|(_, sink)| !sink.fixed() && sink.hits(at.0, at.1));
    if let Some((_, sink)) = over {
        sink.dispatch(&Event::PointerPressed {
            x: *x,
            y: *y,
            button: PointerButton::Primary,
            source: source.clone(),
            count: None,
        });
        sink.dispatch(&Event::PointerReleased {
            x: *x,
            y: *y,
            button: PointerButton::Primary,
            source: source.clone(),
            delivery: *delivery,
        });
    }
}

/// [`dispatch_overlays`] for an event `at` a point, noting every overlay it was dispatched to in `reached`.
fn route(
    entries: &[(u64, Rc<dyn OverlaySink>)],
    captured: Option<Capture>,
    event: &Event,
    (x, y): (f32, f32),
    reached: &mut Vec<u64>,
) -> EventResult {
    let press = matches!(event, Event::PointerPressed { .. });
    let release = matches!(event, Event::PointerReleased { .. });
    let wheel = matches!(event, Event::Scrolled { .. } | Event::ScrollEnded { .. });
    let of_a_gesture = release || matches!(event, Event::PointerMoved { .. });

    // A gesture stays where it began wherever the pointer goes, until it is released.
    match captured.filter(|_| of_a_gesture) {
        Some(Capture::Tree) => {
            if release {
                with_overlays(|r| r.captured = None);
            }
            return EventResult::Ignored;
        }
        Some(Capture::Overlay(cap_id)) => {
            if let Some((_, sink)) = entries.iter().find(|(id, _)| *id == cap_id) {
                reached.push(cap_id);
                sink.dispatch(event);
                if release {
                    with_overlays(|r| r.captured = None);
                }
                return EventResult::Handled;
            }
            // The capturing overlay was dismissed mid-gesture, so drop the stale capture.
            with_overlays(|r| r.captured = None);
        }
        None => {}
    }

    // Topmost first: the overlays, then the layers fixed under them. A modal consumes the event over its whole barrier; a click-through overlay only where a child took it, and a fixed layer the wheel only where a child scrolled by it, otherwise the walk continues below and ultimately to the tree.
    let overlays = entries.iter().rev().filter(|(_, sink)| !sink.fixed());
    let layers = entries.iter().rev().filter(|(_, sink)| sink.fixed());
    for (id, sink) in overlays.chain(layers) {
        if !sink.hits(x, y) {
            continue;
        }
        reached.push(*id);
        let handled = sink.dispatch(event) == EventResult::Handled;
        if handled || (sink.blocking() && !(wheel && sink.fixed())) {
            if press {
                // So following moves and releases route here wherever the pointer goes.
                with_overlays(|r| r.captured = Some(Capture::Overlay(*id)));
            }
            return EventResult::Handled;
        }
    }
    if press {
        with_overlays(|r| r.captured = Some(Capture::Tree));
    }
    EventResult::Ignored
}

/// The boxes every overlay and fixed layer of the active surface draws over the page now, in surface coordinates: see [`OverlaySink::drawn_boxes`].
pub fn drawn_by_overlays() -> Vec<Rect> {
    // Snapshot first, as dispatch does: reading a box's layout may flush effects that register or unregister an overlay.
    let sinks: Vec<Rc<dyn OverlaySink>> =
        with_overlays_ref(|r| r.entries.iter().map(|(_, sink)| Rc::clone(sink)).collect());
    sinks.iter().flat_map(|sink| sink.drawn_boxes()).collect()
}

/// Makes `reached` the overlays `under` a hover, and sends every one the hover reached before and not now `left`.
fn leave_unreached(
    under: fn(&mut OverlayRegistry) -> &mut Vec<u64>,
    reached: Vec<u64>,
    left: &Event,
) {
    // Read after the dispatch, so an overlay the hover itself took down is not told anything.
    let unreached: Vec<Rc<dyn OverlaySink>> = with_overlays(|r| {
        let mut previous = std::mem::replace(under(r), reached.clone());
        previous.retain(|id| !reached.contains(id));
        r.entries
            .iter()
            .filter(|(id, _)| previous.contains(id))
            .map(|(_, sink)| Rc::clone(sink))
            .collect()
    });
    for sink in unreached {
        sink.dispatch(left);
    }
}

#[cfg(test)]
fn reset() {
    with_overlays(|r| *r = OverlayRegistry::new());
}

#[cfg(test)]
#[path = "overlay_dispatch.test.rs"]
mod tests;
