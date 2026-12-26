//! Priority pointer and wheel routing for overlays: modals, dropdowns, toasts.
//!
//! Overlays paint on top (their draw commands are hoisted to the end at compose time, see `segment.rs`), but event dispatch is an in-tree, document-order `on_event` walk. An overlay declared deep in the tree would therefore be reached *late* in the walk — background content earlier in document order would hit-test the same point first and steal the click, and nothing would stop a press from reaching the content *behind* a modal.
//!
//! This registry closes that gap by mirroring the compose-time hoist in the event layer: an [`Overlay`] registers an [`OverlaySink`], and the top-level dispatcher ([`ComponentList::on_event`]) consults the registry *before* walking the tree. A positioned pointer event whose point falls inside an overlay's content is dispatched to that overlay (topmost first) and consumed — so the tree walk never runs for it and the content behind is blocked. The wheel is routed the same way, by the point it turns over, so the page behind a modal stays still. A press outside every overlay falls through to the tree as before, so a scrim that fills the viewport reads as a modal (blocks everything) while a small toast blocks only clicks that actually land on it — the content rect is the coarse barrier.
//!
//! Click-through: an overlay may opt out of blocking ([`OverlaySink::blocking`] = false). Then, even for a point inside its content rect, the event is consumed only when one of its children actually handles it; otherwise it falls through to the overlays/tree behind. This is how a full-viewport toast or tooltip layer stays non-modal — clicks on its transparent area reach the page, only its visible panel captures.
//!
//! Capture: the overlay that handles a press captures the gesture, so the following moves/releases route to it regardless of where the pointer travels (a drag started in an overlay keeps tracking after the pointer leaves the overlay's box), until the release. A press no overlay took captures the gesture for the tree the same way, so an overlay that opens under a pointer still held down — a menu a long press opened — does not take the release from the box that was pressed.

use std::rc::Rc;

use geometry_core::Rect;
use platform_core::Event;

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
    hovered: Vec<u64>,
    next_id: u64,
}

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
            hovered: Vec::new(),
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
        r.hovered.retain(|hovered| *hovered != id);
        if r.captured == Some(Capture::Overlay(id)) {
            r.captured = None;
        }
    });
}

/// Where on the surface `event` happened, for one the overlays are offered ahead of the tree: what the pointer does and what the wheel does under it. `None` for every other event, which the tree's own walk carries into them.
pub fn overlay_point(event: &Event) -> Option<(f32, f32)> {
    match event {
        Event::PointerPressed { x, y, .. }
        | Event::PointerMoved { x, y, .. }
        | Event::PointerReleased { x, y, .. }
        | Event::Scrolled { x, y, .. }
        | Event::ScrollEnded { x, y } => Some((*x as f32, *y as f32)),
        _ => None,
    }
}

/// Routes a positioned pointer event to the overlay layer with priority over the main tree. Returns `Handled` when an overlay consumed the event (the caller then skips the tree walk, blocking content behind the overlay — but for a move, which the tree still hears with everything in it covered, so a box hovered under the overlay hears the pointer leave it) and `Ignored` when it should fall through to the tree (no overlays, a gesture pressed in the tree, or a press outside every overlay). The wheel is offered where the pointer is, whatever gesture is under way: a modal keeps the turns it does not scroll by, and a click-through overlay lets through those no child took. Every other event returns `Ignored`, so keyboard and `CursorLeft` keep broadcasting through the tree.
///
/// A move reaches only the overlays it lands on, where the tree broadcasts one to every box. So an overlay the previous move reached and this one does not is sent [`Event::CursorLeft`], which is how its hover settles once the pointer is off it.
pub fn dispatch_overlays(event: &Event) -> EventResult {
    if matches!(event, Event::CursorLeft) {
        // The tree walk carries it into every overlay's content, so nothing here has to be told twice.
        with_overlays(|r| r.hovered.clear());
        return EventResult::Ignored;
    }
    // Asked before the snapshot below, which is not free: taking it for a key press cloned the whole registry to answer `Ignored`.
    let Some(at) = overlay_point(event) else {
        return EventResult::Ignored;
    };
    // Snapshot and drop the borrow before dispatching: a handler may write signals whose deferred flush registers or unregisters an overlay, which would re-enter the borrow.
    let (entries, captured) = with_overlays_ref(|r| (r.entries.clone(), r.captured));
    let mut reached = Vec::new();
    let result = route(&entries, captured, event, at, &mut reached);
    if matches!(event, Event::PointerMoved { .. }) {
        leave_unreached(reached);
    }
    result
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

    // A gesture stays where it began wherever the pointer goes, until it is released.
    match captured.filter(|_| !press && !wheel) {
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

    // Topmost first: the overlays, then the layers fixed under them. A modal consumes the event over its whole barrier; a click-through overlay only where a child took it, otherwise the walk continues below and ultimately to the tree.
    let overlays = entries.iter().rev().filter(|(_, sink)| !sink.fixed());
    let layers = entries.iter().rev().filter(|(_, sink)| sink.fixed());
    for (id, sink) in overlays.chain(layers) {
        if !sink.hits(x, y) {
            continue;
        }
        reached.push(*id);
        let handled = sink.dispatch(event) == EventResult::Handled;
        if sink.blocking() || handled {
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

/// Makes `reached` the overlays under the pointer, and sends every one the previous move reached and this one did not [`Event::CursorLeft`].
fn leave_unreached(reached: Vec<u64>) {
    // Read after the dispatch, so an overlay the move itself took down is not told anything.
    let left: Vec<Rc<dyn OverlaySink>> = with_overlays(|r| {
        let previous = std::mem::replace(&mut r.hovered, reached);
        previous
            .into_iter()
            .filter(|id| !r.hovered.contains(id))
            .filter_map(|id| {
                r.entries
                    .iter()
                    .find(|(entry, _)| *entry == id)
                    .map(|(_, sink)| Rc::clone(sink))
            })
            .collect()
    });
    for sink in left {
        sink.dispatch(&Event::CursorLeft);
    }
}

#[cfg(test)]
fn reset() {
    with_overlays(|r| *r = OverlayRegistry::new());
}

#[cfg(test)]
#[path = "overlay_dispatch.test.rs"]
mod tests;
