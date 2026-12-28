//! What a [`Visitor`](super::Visitor) acts on: a surface, the simulated seat whose script reaches it, and the time that passes on it.

use std::rc::Rc;
use std::time::Duration;

use platform_core::{AppAttention, Connection};
use platform_headless::{HeadlessSeat, SeatEvent, SeatStep};

use ui_core::accessibility::{Located, located};

use crate::runner::FRAME_BUDGET;
use crate::{AccessNode, Event, NestedCanvas, Size, motion};

use super::visitor::SETTLE_ROUNDS;
use super::{Frame, PlayError, PlayResult};

/// A surface a visitor drives, whichever way what it shows is mounted.
pub(super) trait Stage {
    /// What an error calls it.
    fn name(&self) -> &'static str;

    /// The id its seat knows it by.
    fn id(&self) -> platform_core::SurfaceId;

    fn size(&self) -> Size;

    fn frame(&self) -> Frame;

    fn snapshot(&self) -> Vec<AccessNode>;

    /// The snapshot, with where each of its nodes is.
    fn located(&self) -> Vec<Located>;

    /// Runs `act` with the surface's world active.
    fn enter(&self, act: &mut dyn FnMut());

    /// Does `steps` one after another, each through the path an event of its window takes. Fails where one waits on a surface that never takes it.
    fn perform(&self, steps: Vec<SeatStep>) -> PlayResult;

    /// Does `steps`, which press Tab, or Shift and Tab. Answers whether the key stepped off the end of the focus order and out of the surface.
    fn tab(&self, steps: Vec<SeatStep>) -> Result<bool, PlayError>;

    /// Moves the surface's clock `by`, running nothing that comes due.
    fn pass(&self, by: Duration);

    /// How long until the surface's next timer comes due on its clock; `None` when none waits.
    fn next_timer(&self) -> Option<Duration>;

    /// Runs every timer already due and every animation to its end, laying out what they change, the way a runner settles a page before its first frame. No time passes.
    fn settle(&self);

    /// Whether the application closed the window, after which it hears nothing more.
    fn has_closed(&self) -> bool;

    /// Gives the surface a new size, in logical pixels, laid out by the time it settles.
    fn resize(&self, size: Size);

    /// Has what the surface shows find somebody using it, only seeing it, or neither.
    fn set_app_attention(&self, attention: AppAttention);

    /// Has what the surface shows find a network, or none.
    fn set_connection(&self, connection: Connection);

    /// Runs the background work the surface held, and hands back what it found. Answers whether there was any.
    fn run_tasks(&self) -> bool;
}

impl dyn Stage {
    pub(super) fn within<R>(&self, read: impl FnOnce() -> R) -> R {
        let mut read = Some(read);
        let mut out = None;
        self.enter(&mut || out = read.take().map(|read| read()));
        out.expect("a stage runs what it is entered for")
    }

    /// Lets `by` pass from one due timer to the next, each run and settled at its own moment, so one that schedules another has that run in its turn. What comes due as the last of `by` passes runs as the surface next settles.
    pub(super) fn let_pass(&self, by: Duration) {
        let mut left = by;
        let mut has_fired = false;
        while let Some(due) = self.next_timer() {
            // A timer that keeps scheduling itself for at once runs once a frame, as it would under a runner, rather than for ever at one moment.
            let due = match has_fired && due < SOONEST {
                true => FRAME_BUDGET,
                false => due,
            };
            if due > left {
                break;
            }
            self.pass(due);
            left -= due;
            self.settle();
            has_fired = true;
        }
        self.pass(left);
    }
}

/// How soon after a timer ran the next one is taken to be due at once.
const SOONEST: Duration = Duration::from_millis(1);

/// Runs `act` with every animation started or in flight going straight to its end.
pub(super) fn without_motion(act: impl FnOnce()) {
    let scale = motion::scale();
    motion::set_scale(0.0);
    act();
    motion::set_scale(scale);
}

/// The id every canvas answers to on the seat its visitor holds, which reaches no other.
const CANVAS: platform_core::SurfaceId = platform_core::SurfaceId(0);

/// A canvas whoever mounted it holds, beside whatever else is on the thread: its events, its clock and its work are its own.
pub(super) struct CanvasStage {
    canvas: Rc<NestedCanvas>,
    seat: HeadlessSeat,
}

impl CanvasStage {
    pub(super) fn new(canvas: Rc<NestedCanvas>) -> Self {
        reactive_core::hold_tasks(canvas.surface().handle());
        Self {
            canvas,
            seat: HeadlessSeat::new(),
        }
    }

    /// Hands every event `steps` come to over to `deliver`, once whatever asks the keyboard has heard it; the modifiers held are heard by nothing else.
    fn play_out(&self, steps: Vec<SeatStep>, mut deliver: impl FnMut(&Event)) {
        self.seat.script(steps);
        while self.seat.is_busy() {
            for event in self.seat.take_events(CANVAS) {
                let event = match event {
                    SeatEvent::Event(event) => event,
                    SeatEvent::CloseRequest => unreachable!("a canvas has no window to close"),
                };
                crate::backend::observe_keyboard(&event);
                if !matches!(event, Event::ModifiersChanged { .. }) {
                    deliver(&event);
                }
            }
        }
    }

    fn deliver(&self, event: &Event) {
        crate::backend::observe_pointer(event);
        self.canvas.dispatch_own(event);
    }
}

impl Stage for CanvasStage {
    fn name(&self) -> &'static str {
        "canvas"
    }

    fn id(&self) -> platform_core::SurfaceId {
        CANVAS
    }

    fn size(&self) -> Size {
        self.canvas.size()
    }

    fn frame(&self) -> Frame {
        Frame::capture(&self.canvas)
    }

    fn snapshot(&self) -> Vec<AccessNode> {
        self.canvas.access_snapshot()
    }

    fn located(&self) -> Vec<Located> {
        let commands = self.canvas.frame_commands();
        self.canvas.with_entered(|| located(&commands))
    }

    fn enter(&self, act: &mut dyn FnMut()) {
        self.canvas.with_entered(act);
    }

    fn perform(&self, steps: Vec<SeatStep>) -> PlayResult {
        if steps.iter().any(|step| matches!(step, SeatStep::Window(_))) {
            return Err(PlayError::new("a canvas has no window to close"));
        }
        self.play_out(steps, |event| self.deliver(event));
        Ok(())
    }

    /// The key moves the keyboard along the canvas's own order, as the surface around a canvas has it do.
    fn tab(&self, steps: Vec<SeatStep>) -> Result<bool, PlayError> {
        let mut left = false;
        self.play_out(steps, |event| match event {
            Event::KeyPressed(_) => left |= self.canvas.tab(event),
            event => self.deliver(event),
        });
        Ok(left)
    }

    fn pass(&self, by: Duration) {
        reactive_core::advance_surface_clock(self.canvas.surface().handle(), by);
    }

    fn next_timer(&self) -> Option<Duration> {
        reactive_core::next_timer_in(self.canvas.surface().handle())
    }

    fn settle(&self) {
        without_motion(|| {
            for _ in 0..SETTLE_ROUNDS {
                reactive_core::fire_timers();
                self.canvas.with_entered(motion::tick);
                self.canvas.relayout_if_dirty();
                if !motion::has_active() && self.next_timer() != Some(Duration::ZERO) {
                    break;
                }
            }
        });
        ui_core::end_keyboard_frame();
    }

    fn has_closed(&self) -> bool {
        false
    }

    fn resize(&self, size: Size) {
        self.canvas.resize(size);
    }

    fn set_app_attention(&self, attention: AppAttention) {
        self.canvas.set_app_attention(Some(attention));
    }

    fn set_connection(&self, connection: Connection) {
        self.canvas.set_connection(Some(connection));
    }

    fn run_tasks(&self) -> bool {
        let ran = reactive_core::run_held_tasks(self.canvas.surface().handle());
        reactive_core::drain_tasks();
        ran
    }
}

impl Drop for CanvasStage {
    fn drop(&mut self) {
        reactive_core::release_tasks(self.canvas.surface().handle());
    }
}
