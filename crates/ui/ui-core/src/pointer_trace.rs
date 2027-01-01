//! What a pointer event lands on, noted as it is dispatched, so whoever drives an interface from outside learns whether what it pointed at took the event or something drawn over it did.

use geometry_core::Rect;
use layout_core::NodeId;
use platform_core::{Event, FocusId};
use reactive_core::{SurfaceHandle, current_surface, enter_surface_if_alive};

use crate::input_region::{drawn_within, lineage, uncut};
use crate::scroll_viewports_of;

/// A box on the surface its id belongs to, `None` for the thread's ambient one.
type SurfaceBox = (Option<SurfaceHandle>, NodeId);

/// The pointer event whose dispatch [`trace_pointer`] notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TracedEvent {
    /// The pointer moving, which lands on everything under it that hears it uncovered.
    Move,
    /// A button or a finger going down.
    Press,
    /// The wheel turning.
    Wheel,
}

impl TracedEvent {
    fn of(event: &Event) -> Option<Self> {
        match event {
            Event::PointerMoved { .. } => Some(Self::Move),
            Event::PointerPressed { .. } => Some(Self::Press),
            Event::Scrolled { .. } => Some(Self::Wheel),
            _ => None,
        }
    }
}

struct Landed {
    at: SurfaceBox,
    /// The box and every one it is drawn inside, on its surface.
    within: Vec<NodeId>,
    /// The box and every one it was declared inside, on its surface.
    lineage: Vec<NodeId>,
    /// Whether nothing inside it was landed on.
    is_innermost: bool,
}

struct Tracing {
    event: TracedEvent,
    landed: Vec<Landed>,
    keyboard_to: Vec<FocusId>,
}

reactive_core::dropless_thread_local! {
    static TRACING: released Option<Tracing> = const { None };
}

/// Runs `drive`, which dispatches one `event`, and says which boxes it landed on.
pub fn trace_pointer<R>(event: TracedEvent, drive: impl FnOnce() -> R) -> (R, PointerTrace) {
    let tracing = Tracing {
        event,
        landed: Vec::new(),
        keyboard_to: Vec::new(),
    };
    let outer = TRACING.with(|t| t.replace(Some(tracing)));
    let _restored = Restored(outer);
    let driven = drive();
    let trace = TRACING.with(|t| t.take()).map(|tracing| PointerTrace {
        landed: tracing.landed,
        keyboard_to: tracing.keyboard_to,
    });
    (driven, trace.unwrap_or_default())
}

/// Notes that whatever the traced dispatch reached asked for the keyboard to go to `id`.
pub(crate) fn keyboard_asked_for(id: FocusId) {
    TRACING.with(|t| {
        if let Some(tracing) = t.borrow_mut().as_mut() {
            tracing.keyboard_to.push(id);
        }
    });
}

struct Restored(Option<Tracing>);

impl Drop for Restored {
    fn drop(&mut self) {
        TRACING.with(|t| t.replace(self.0.take()));
    }
}

/// Where the notes of a dispatch stood as it reached a box, for noting that box once what is inside it was asked.
#[derive(Clone, Copy)]
pub(crate) struct Mark(Option<usize>);

/// The notes so far, when `event` is the one being traced.
pub(crate) fn mark(event: &Event) -> Mark {
    Mark(TRACING.with(|t| {
        t.borrow()
            .as_ref()
            .filter(|tracing| Some(tracing.event) == TracedEvent::of(event))
            .map(|tracing| tracing.landed.len())
    }))
}

impl Mark {
    /// Notes that the event landed on `node`, reached at this mark.
    pub(crate) fn landed(self, node: NodeId) {
        let Some(before) = self.0 else {
            return;
        };
        let landed = Landed {
            at: (current_surface(), node),
            within: drawn_within(node).collect(),
            lineage: lineage(node).collect(),
            is_innermost: false,
        };
        TRACING.with(|t| {
            if let Some(tracing) = t.borrow_mut().as_mut() {
                let is_innermost = tracing.landed.len() == before;
                tracing.landed.push(Landed {
                    is_innermost,
                    ..landed
                });
            }
        });
    }

    /// [`landed`](Self::landed) where `is_reached`, which is asked only while the event is traced: a move asks every box of a tree.
    pub(crate) fn landed_if(self, node: NodeId, is_reached: impl FnOnce() -> bool) {
        if self.0.is_some() && is_reached() {
            self.landed(node);
        }
    }

    /// Whether anything was landed on since.
    pub(crate) fn is_passed(self) -> bool {
        self.0.is_some_and(|before| {
            TRACING.with(|t| {
                t.borrow()
                    .as_ref()
                    .is_some_and(|tracing| tracing.landed.len() > before)
            })
        })
    }

    /// Drops what was noted since, the event having gone on to what lies beneath.
    pub(crate) fn passed_through(self) {
        let Some(before) = self.0 else {
            return;
        };
        TRACING.with(|t| {
            if let Some(tracing) = t.borrow_mut().as_mut() {
                tracing.landed.truncate(before);
            }
        });
    }
}

/// How far a scroll moves to bring something into view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    /// No further than it has to.
    Nearest,
    /// Until it stands in the middle of the view, clear of whatever is drawn over the view's edges.
    Centered,
}

/// Where a node of a snapshot is: the boxes it is in, and how much of it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// The box it was read for, or the one it is drawn in, then every box that one is drawn inside, out through the surfaces it is nested in.
    boxes: Vec<SurfaceBox>,
    /// The part of its rect no scroll or clip around it hides and the surface holds; `None` when none of it shows.
    pub in_view: Option<Rect>,
}

impl Place {
    /// The place of what fills `rect` on the active surface, read for `node` or drawn in it.
    pub(crate) fn of(node: Option<NodeId>, rect: Rect) -> Self {
        let surface = current_surface();
        Self {
            boxes: node
                .into_iter()
                .flat_map(drawn_within)
                .map(|at| (surface, at))
                .collect(),
            in_view: uncut(node, rect),
        }
    }

    /// The place of what a surface of another program says fills `rect`, whose boxes are its own.
    pub(crate) fn reported(rect: Rect) -> Self {
        Self {
            boxes: Vec::new(),
            in_view: Some(rect),
        }
    }

    /// Scrolls it into view in every scroll around it, on its own surface first and then on each one that is nested in.
    pub(crate) fn reveal(&self, reveal: Reveal) {
        let mut scrolled = None;
        for &(surface, node) in &self.boxes {
            if scrolled.replace(surface) != Some(surface) {
                enter_surface_if_alive(surface, || reveal_on_its_surface(node, reveal));
            }
        }
    }

    /// This place on a surface nested in another, as that one shows it: what shows of it there through `frame`, the place of all the surface it is on.
    pub(crate) fn inside(mut self, frame: &Place, show: impl FnOnce(Rect) -> Rect) -> Self {
        self.boxes.extend(&frame.boxes);
        self.in_view = self
            .in_view
            .and_then(|rect| show(rect).intersect(frame.in_view?));
        self
    }
}

/// Scrolls `node` into view in every scroll of the active surface it sits in.
fn reveal_on_its_surface(node: NodeId, reveal: Reveal) {
    match reveal {
        Reveal::Nearest => {
            crate::focus::scroll_into_view(node, None);
        }
        Reveal::Centered => {
            let mut item = node;
            for viewport in scroll_viewports_of(node) {
                let _ = viewport.reveal_at_center(item);
                item = viewport.area();
            }
        }
    }
}

/// What dispatching a pointer event came to.
#[derive(Default)]
pub struct PointerTrace {
    /// The boxes it landed on, innermost first along each branch it took.
    landed: Vec<Landed>,
    keyboard_to: Vec<FocusId>,
}

impl PointerTrace {
    /// What took the event from the node at `place`: `None` where it landed on that node, on something inside it, or on a box around it with nothing over the node.
    pub fn taker(&self, place: &Place) -> Option<Taker> {
        let target = place.boxes.first()?;
        let reached = |landed: &Landed| {
            (landed.at.0 == target.0 && landed.within.contains(&target.1))
                || (landed.is_innermost && place.boxes.contains(&landed.at))
        };
        if self.landed.iter().any(reached) {
            return None;
        }
        self.landed
            .iter()
            .find(|landed| landed.is_innermost)
            .map(|landed| Taker {
                around: landed
                    .lineage
                    .iter()
                    .map(|&node| (landed.at.0, node))
                    .collect(),
            })
    }

    /// Whether what the event reached asked for the keyboard to go to `id`, as a caption hands a press on to its field.
    pub fn gave_keyboard_to(&self, id: FocusId) -> bool {
        self.keyboard_to.contains(&id)
    }
}

/// The box that took a pointer event from the node it was meant for.
#[derive(Clone, Debug)]
pub struct Taker {
    around: Vec<SurfaceBox>,
}

impl Taker {
    /// Which of `places` a reader calls it by: the first that is it or is drawn in it, or the innermost around it that is not around `target` as well. `None` where nothing it draws is read.
    pub fn called<'a>(
        &self,
        target: &Place,
        places: impl Iterator<Item = &'a Place> + Clone,
    ) -> Option<usize> {
        let taken = self.around.first()?;
        places
            .clone()
            .position(|place| place.boxes.contains(taken))
            .or_else(|| {
                self.around
                    .iter()
                    .filter(|at| !target.boxes.contains(at))
                    .find_map(|at| {
                        places
                            .clone()
                            .position(|place| place.boxes.first() == Some(at))
                    })
            })
    }
}

#[cfg(test)]
#[path = "pointer_trace.test.rs"]
mod tests;
