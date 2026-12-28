//! A simulated seat: one pointer with its data device, one keyboard and one finger, shared by every headless window attached to it, in one run or across runs on other threads, the way a compositor's seat is shared by every client.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;

use platform_core::{
    Delivery, DragOutcome, DropAnswer, Event, Key, KeyPress, ModifiersState, NamedKey,
    OutgoingDrag, PointerButton, PointerSource, PressCount, ScrollDelta, SurfaceId,
};

/// What the person at the seat does next with one of its devices. A script takes any of the three on its own, or this one where it mixes them.
#[derive(Debug, Clone, PartialEq)]
pub enum SeatStep {
    /// Something done with the mouse.
    Pointer(PointerStep),
    /// Something done with a finger on a touch screen.
    Finger(FingerStep),
    /// Something done with the keyboard.
    Key(KeyStep),
    /// Something done with the window itself.
    Window(WindowStep),
}

impl From<PointerStep> for SeatStep {
    fn from(step: PointerStep) -> Self {
        Self::Pointer(step)
    }
}

impl From<FingerStep> for SeatStep {
    fn from(step: FingerStep) -> Self {
        Self::Finger(step)
    }
}

impl From<KeyStep> for SeatStep {
    fn from(step: KeyStep) -> Self {
        Self::Key(step)
    }
}

impl From<WindowStep> for SeatStep {
    fn from(step: WindowStep) -> Self {
        Self::Window(step)
    }
}

/// What the person at the seat does next with a window, out of the app's reach.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowStep {
    /// They ask the window system to close the window of `surface`, as by the button it draws on it.
    Close {
        /// The surface the window shows.
        surface: SurfaceId,
    },
}

/// What the seat has for a surface.
#[derive(Debug, Clone, PartialEq)]
pub enum SeatEvent {
    /// An event of one of its devices.
    Event(Event),
    /// The person asked for its window to close.
    CloseRequest,
}

impl From<Event> for SeatEvent {
    fn from(event: Event) -> Self {
        Self::Event(event)
    }
}

/// What the person at the seat does next with the mouse, in logical coordinates of the surface named.
#[derive(Debug, Clone, PartialEq)]
pub enum PointerStep {
    /// `button` goes down at `x`, `y` on `surface`, the pointer first moving there.
    Press {
        /// The surface the point is on.
        surface: SurfaceId,
        /// Horizontal position in logical coordinates of `surface`.
        x: f64,
        /// Vertical position in logical coordinates of `surface`.
        y: f64,
        /// The button that goes down, which the next release lets go.
        button: PointerButton,
        /// Which press of a run it is, for a script that says so however long it takes between them; `None` leaves the runner to count it by its time and place.
        count: Option<PressCount>,
    },
    /// The pointer moves to `x`, `y` on `surface`; with a drag in flight, the drag moves with it.
    Move {
        /// The surface the point is on.
        surface: SurfaceId,
        /// Horizontal position in logical coordinates of `surface`.
        x: f64,
        /// Vertical position in logical coordinates of `surface`.
        y: f64,
    },
    /// The wheel turns with the pointer at `x`, `y` on `surface`, whether or not the pointer moved there first.
    Turn {
        /// The surface the point is on.
        surface: SurfaceId,
        /// Horizontal position in logical coordinates of `surface`.
        x: f64,
        /// Vertical position in logical coordinates of `surface`.
        y: f64,
        /// How far it turns, along the axes an [`Event::Scrolled`] reports: toward the end of what it scrolls is negative.
        delta: ScrollDelta,
    },
    /// The pointer goes where no attached surface is, such as another program or the desktop.
    Leave,
    /// The button held comes up, dropping the drag in flight if there is one.
    Release,
}

/// What the person at the seat does next with one finger, in logical coordinates of the surface it landed on.
#[derive(Debug, Clone, PartialEq)]
pub enum FingerStep {
    /// The finger lands at `x`, `y` on `surface`, and every step until it lifts goes there.
    Land {
        /// The surface the finger is on.
        surface: SurfaceId,
        /// Horizontal position in logical coordinates of `surface`.
        x: f64,
        /// Vertical position in logical coordinates of `surface`.
        y: f64,
    },
    /// The finger slides to `x`, `y`, still on the surface it landed on. Nothing for a finger that is not down.
    Move {
        /// Horizontal position in logical coordinates of the surface it landed on.
        x: f64,
        /// Vertical position in logical coordinates of the surface it landed on.
        y: f64,
    },
    /// The finger lifts where it is.
    Lift,
}

/// What the person at the seat does next with the keyboard, on the surface that has it.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyStep {
    /// `key` goes down and comes up, under the modifiers held.
    Press {
        /// The surface that has the keyboard.
        surface: SurfaceId,
        /// The key, a character as the layout produces it under the modifiers held.
        key: Key,
    },
    /// `text` is typed a key at a time, a line break as Enter and a tab as Tab.
    Type {
        /// The surface that has the keyboard.
        surface: SurfaceId,
        /// What is typed.
        text: String,
    },
    /// Exactly `modifiers` are held from here on, until another step says otherwise.
    Hold {
        /// The surface that has the keyboard.
        surface: SurfaceId,
        /// The modifiers held.
        modifiers: ModifiersState,
    },
}

/// The seat every attached headless window shares. Steps run one at a time, each once every surface it reached has handled what it delivered, so a script reads the same however the runs driving those surfaces interleave.
#[derive(Clone, Default)]
pub struct HeadlessSeat {
    inner: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    seat: Mutex<Seat>,
    /// Told whenever a run reaches the seat, which is what a run waiting on another thread's surface waits for.
    reached: Condvar,
}

#[derive(Default)]
struct Seat {
    steps: VecDeque<SeatStep>,
    delivered: HashMap<SurfaceId, Vec<SeatEvent>>,
    unsettled: HashSet<SurfaceId>,
    homes: HashMap<SurfaceId, Home>,
    pointer: Option<(SurfaceId, f64, f64)>,
    held: Option<PointerButton>,
    finger: Option<(SurfaceId, f64, f64)>,
    modifiers: ModifiersState,
    drag: Option<Drag>,
}

/// Where the run of a surface that reached the seat is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Home {
    Thread(ThreadId),
    /// Its window closed: what is done over it from then on reaches no one.
    Closed,
}

struct Drag {
    source: SurfaceId,
    outgoing: OutgoingDrag,
    over: Option<SurfaceId>,
    answers: HashMap<SurfaceId, Option<DropAnswer>>,
    icon_shown: bool,
}

impl HeadlessSeat {
    /// A seat with no pointer, no script and no drag.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues `steps` after any already waiting.
    pub fn script<S: Into<SeatStep>>(&self, steps: impl IntoIterator<Item = S>) {
        self.lock().steps.extend(steps.into_iter().map(Into::into));
    }

    /// Whether a scripted step or an event the seat delivered is still waiting for a surface.
    pub fn is_busy(&self) -> bool {
        let seat = self.lock();
        !seat.steps.is_empty() || !seat.unsettled.is_empty()
    }

    /// Whether a drag started from an attached surface is in flight.
    pub fn is_dragging(&self) -> bool {
        self.lock().drag.is_some()
    }

    /// Whether the picture following the drag in flight shows; `None` with no drag.
    pub fn drag_icon_shown(&self) -> Option<bool> {
        self.lock().drag.as_ref().map(|drag| drag.icon_shown)
    }

    /// What the seat has for `surface`. Asking when nothing is waiting says the surface handled the last batch, which is what lets the script move on.
    pub fn take_events(&self, surface: SurfaceId) -> Vec<SeatEvent> {
        let mut seat = self.lock();
        if let Some(events) = seat.delivered.remove(&surface) {
            return events;
        }
        seat.unsettled.remove(&surface);
        while seat.unsettled.is_empty()
            && let Some(step) = seat.steps.pop_front()
        {
            seat.run(step);
        }
        seat.delivered.remove(&surface).unwrap_or_default()
    }

    /// Tells the seat `surface` is a window of a run on this thread.
    pub(crate) fn attach(&self, surface: SurfaceId) {
        let home = Home::Thread(thread::current().id());
        self.lock().homes.insert(surface, home);
    }

    /// Tells the seat the window of `surface` closed, so what it had for it is no longer waited on.
    pub(crate) fn close(&self, surface: SurfaceId) {
        let mut seat = self.lock();
        seat.homes.insert(surface, Home::Closed);
        seat.delivered.remove(&surface);
        seat.unsettled.remove(&surface);
    }

    pub(crate) fn start_drag(&self, surface: SurfaceId, outgoing: OutgoingDrag) -> bool {
        let mut seat = self.lock();
        let Some((under, x, y)) = seat.pointer else {
            return false;
        };
        if seat.held.is_none()
            || under != surface
            || seat.drag.is_some()
            || outgoing.data.is_empty()
        {
            return false;
        }
        seat.drag = Some(Drag {
            source: surface,
            outgoing,
            over: None,
            answers: HashMap::new(),
            icon_shown: true,
        });
        seat.drag_over(surface, x, y);
        true
    }

    pub(crate) fn answer_drag(&self, surface: SurfaceId, answer: Option<DropAnswer>) {
        if let Some(drag) = self.lock().drag.as_mut() {
            drag.answers.insert(surface, answer);
        }
    }

    pub(crate) fn show_drag_icon(&self, shown: bool) {
        if let Some(drag) = self.lock().drag.as_mut() {
            drag.icon_shown = shown;
        }
    }

    /// Waits while the next step waits on a surface none of `surfaces` is, which only a run on another thread can take, for at most `patience`; whether it stopped waiting before then. One of another run on this thread takes nothing while this one waits, so it is not waited for at all.
    pub(crate) fn wait_on_others(&self, surfaces: &[SurfaceId], patience: Duration) -> bool {
        let seat = self
            .inner
            .seat
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if seat.waits_on_others(surfaces) && seat.waits_on_this_thread() {
            return false;
        }
        let (seat, waited) = self
            .inner
            .reached
            .wait_timeout_while(seat, patience, |seat| seat.waits_on_others(surfaces))
            .unwrap_or_else(PoisonError::into_inner);
        drop(seat);
        !waited.timed_out()
    }

    fn lock(&self) -> Reached<'_> {
        Reached {
            seat: self
                .inner
                .seat
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            reached: &self.inner.reached,
        }
    }
}

/// The seat as one run holds it, telling every run waiting on it once let go.
struct Reached<'a> {
    seat: MutexGuard<'a, Seat>,
    reached: &'a Condvar,
}

impl Drop for Reached<'_> {
    fn drop(&mut self) {
        self.reached.notify_all();
    }
}

impl std::ops::Deref for Reached<'_> {
    type Target = Seat;

    fn deref(&self) -> &Seat {
        &self.seat
    }
}

impl std::ops::DerefMut for Reached<'_> {
    fn deref_mut(&mut self) -> &mut Seat {
        &mut self.seat
    }
}

impl Seat {
    fn waits_on_others(&self, surfaces: &[SurfaceId]) -> bool {
        !self.unsettled.is_empty()
            && !surfaces.iter().any(|surface| {
                self.unsettled.contains(surface) || self.delivered.contains_key(surface)
            })
    }

    /// Whether every surface the next step waits on is a window of a run on the calling thread.
    fn waits_on_this_thread(&self) -> bool {
        let here = Home::Thread(thread::current().id());
        self.unsettled
            .iter()
            .all(|surface| self.homes.get(surface) == Some(&here))
    }

    fn deliver(&mut self, surface: SurfaceId, event: impl Into<SeatEvent>) {
        if self.homes.get(&surface) == Some(&Home::Closed) {
            return;
        }
        self.delivered
            .entry(surface)
            .or_default()
            .push(event.into());
        self.unsettled.insert(surface);
    }

    fn run(&mut self, step: SeatStep) {
        match step {
            SeatStep::Pointer(step) => self.point(step),
            SeatStep::Finger(step) => self.touch(step),
            SeatStep::Key(step) => self.strike(step),
            SeatStep::Window(WindowStep::Close { surface }) => {
                self.deliver(surface, SeatEvent::CloseRequest)
            }
        }
    }

    fn touch(&mut self, step: FingerStep) {
        let source = PointerSource::Touch { id: 0 };
        let button = PointerButton::Primary;
        match step {
            FingerStep::Land { surface, x, y } => {
                self.finger = Some((surface, x, y));
                self.deliver(
                    surface,
                    Event::PointerPressed {
                        x,
                        y,
                        button,
                        source,
                        count: None,
                    },
                );
            }
            FingerStep::Move { x, y } => {
                if let Some(finger) = &mut self.finger {
                    let surface = finger.0;
                    *finger = (surface, x, y);
                    self.deliver(surface, Event::PointerMoved { x, y, source });
                }
            }
            FingerStep::Lift => {
                if let Some((surface, x, y)) = self.finger.take() {
                    self.deliver(
                        surface,
                        Event::PointerReleased {
                            x,
                            y,
                            button,
                            source,
                            delivery: Delivery::Direct,
                        },
                    );
                }
            }
        }
    }

    fn strike(&mut self, step: KeyStep) {
        match step {
            KeyStep::Press { surface, key } => self.strike_key(surface, key),
            KeyStep::Type { surface, text } => {
                for c in text.chars() {
                    let key = match c {
                        '\n' => Key::Named(NamedKey::Enter),
                        '\t' => Key::Named(NamedKey::Tab),
                        c => Key::Char(c),
                    };
                    self.strike_key(surface, key);
                }
            }
            KeyStep::Hold { surface, modifiers } => {
                self.modifiers = modifiers;
                self.deliver(surface, Event::ModifiersChanged { modifiers });
            }
        }
    }

    fn strike_key(&mut self, surface: SurfaceId, key: Key) {
        let modifiers = self.modifiers;
        self.deliver(
            surface,
            Event::KeyPressed(KeyPress::typed(key.clone()).with_modifiers(modifiers)),
        );
        self.deliver(surface, Event::KeyReleased { key, modifiers });
    }

    fn point(&mut self, step: PointerStep) {
        match step {
            PointerStep::Press {
                surface,
                x,
                y,
                button,
                count,
            } => {
                self.pointer = Some((surface, x, y));
                self.held = Some(button);
                let source = PointerSource::Mouse;
                self.deliver(
                    surface,
                    Event::PointerMoved {
                        x,
                        y,
                        source: source.clone(),
                    },
                );
                self.deliver(
                    surface,
                    Event::PointerPressed {
                        x,
                        y,
                        button,
                        source,
                        count,
                    },
                );
            }
            PointerStep::Move { surface, x, y } => {
                let left = self
                    .pointer
                    .map(|(from, ..)| from)
                    .filter(|&from| from != surface);
                self.pointer = Some((surface, x, y));
                if self.drag.is_some() {
                    self.drag_over(surface, x, y);
                    return;
                }
                if let Some(from) = left {
                    self.deliver(from, Event::CursorLeft);
                }
                self.deliver(
                    surface,
                    Event::PointerMoved {
                        x,
                        y,
                        source: PointerSource::Mouse,
                    },
                );
            }
            PointerStep::Turn {
                surface,
                x,
                y,
                delta,
            } => self.deliver(
                surface,
                Event::Scrolled {
                    delta,
                    x,
                    y,
                    delivery: Delivery::Direct,
                },
            ),
            PointerStep::Leave => {
                let left = self.pointer.take().map(|(from, ..)| from);
                let left = match self.drag.as_mut() {
                    Some(drag) => drag.over.take().map(|over| (over, Event::DragLeft)),
                    None => left.map(|from| (from, Event::CursorLeft)),
                };
                if let Some((surface, event)) = left {
                    self.deliver(surface, event);
                }
            }
            PointerStep::Release => {
                let held = self.held.take();
                match self.drag.take() {
                    Some(drag) => self.drop_here(drag),
                    None => {
                        if let Some(((surface, x, y), button)) = self.pointer.zip(held) {
                            self.deliver(
                                surface,
                                Event::PointerReleased {
                                    x,
                                    y,
                                    button,
                                    source: PointerSource::Mouse,
                                    delivery: Delivery::Direct,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    fn drag_over(&mut self, surface: SurfaceId, x: f64, y: f64) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let left = drag.over.replace(surface).filter(|&over| over != surface);
        let offer = drag.outgoing.offer();
        if let Some(over) = left {
            self.deliver(over, Event::DragLeft);
        }
        self.deliver(surface, Event::DragOver { x, y, offer });
    }

    fn drop_here(&mut self, drag: Drag) {
        let target = drag.over.zip(self.pointer);
        let delivered = target.and_then(|(over, (_, x, y))| {
            let answer = drag.answers.get(&over).cloned().flatten()?;
            let data = drag.outgoing.deliver(&answer)?;
            Some((over, x, y, data))
        });
        let outcome = match delivered {
            Some((over, x, y, data)) => {
                let action = data.action;
                self.deliver(over, Event::Dropped { x, y, data });
                DragOutcome::Dropped(action)
            }
            None => {
                if let Some((over, _)) = target {
                    self.deliver(over, Event::DragLeft);
                }
                DragOutcome::Canceled
            }
        };
        self.deliver(drag.source, Event::DragEnded { outcome });
    }
}

#[cfg(test)]
#[path = "seat.test.rs"]
mod tests;
