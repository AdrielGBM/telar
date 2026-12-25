//! What a scroll keeps doing after the finger lets go.
//!
//! A drag that ends while still moving does not stop where it was released: it carries on and slows down, and every platform's scroll does this because a list that stops dead reads as one that caught on something. Telar's own scroll had none — measured on a phone, three offsets over thirty-four milliseconds and then nothing.
//!
//! Not an [`Animated`](motion_core::Animated), and the difference is the point: an animation eases a value between two endpoints it knows in advance. A fling has no endpoint. It has a velocity, a decay, and a bound it may or may not reach — where it stops is an outcome, not an input. So it integrates itself against the same frame clock animations use, and stops when it runs out or hits the end of the content.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use reactive_core::RwSignal;
use web_time::Instant;

/// How fast a gesture must still be going, in logical pixels a second, for letting go to mean anything.
///
/// Below it a release is somebody stopping deliberately, and carrying on would be the list disobeying.
const MIN_VELOCITY: f32 = 90.0;

/// Fraction of the velocity left after one second.
///
/// `0.998` per millisecond, which is what the platforms settled on and comes to this over a second. A decay rather than a duration, so a hard flick travels further than a gentle one without either being timed — and measured on a phone: at `0.002` a fling covered a hundred and fifty pixels and was over in a tenth of a second, which reads as the list snagging rather than gliding.
const RETAINED_PER_SECOND: f32 = 0.135;

/// Below this a frame moves the content by well under a pixel, which is a stop.
const STOP_VELOCITY: f32 = 40.0;

/// How long a hand may go without moving before it is resting: a pause is a stop.
const PAUSE: Duration = Duration::from_millis(100);

/// How fast a gesture is going, as a rolling estimate of the movements folded into it: what a scroll carries on at once the finger lets go, and what a panel swiped toward its edge is thrown at.
///
/// Rolling rather than the last delta alone: a finger lifting often reports one short move as it goes, and a fling built from that one sample stops almost immediately no matter how fast the gesture was. Timed by each movement's own moment ([`reactive_core::event_time`]): in a running application the time the platform stamped on it, so moves a stalled loop delivers at once are still as far apart as the hand made them, and a scripted drive that lets time pass between moves is measured as a hand that took that long.
#[derive(Default)]
pub struct GestureVelocity {
    estimate: f32,
    last: Option<Instant>,
}

impl GestureVelocity {
    /// Folds one movement into the estimate. `delta` is how far it moved, in logical pixels.
    pub fn record(&mut self, delta: f32) {
        let since = self.since_last();
        self.last = Some(reactive_core::event_time());
        let Some(since) = since.filter(|since| !since.is_zero() && *since <= PAUSE) else {
            self.estimate = 0.0;
            return;
        };
        let sample = delta / since.as_secs_f32();
        // Weighted toward what just happened, because that is what the hand last did.
        self.estimate = self.estimate * 0.3 + sample * 0.7;
    }

    /// The estimate in logical pixels a second, signed as the deltas were, starting the next gesture over from rest: nothing for a hand that had stopped moving before it let go.
    pub fn take(&mut self) -> f32 {
        let still_moving = self.since_last().is_some_and(|since| since <= PAUSE);
        let estimate = std::mem::take(self).estimate;
        match still_moving {
            true => estimate,
            false => 0.0,
        }
    }

    /// How long before the event being handled the last movement was, or `None` before there was one.
    fn since_last(&self) -> Option<Duration> {
        let last = self.last?;
        Some(reactive_core::event_time().saturating_duration_since(last))
    }

    /// Forgets the gesture without reading it.
    pub fn clear(&mut self) {
        self.estimate = 0.0;
        self.last = None;
    }
}

/// One scroll offset carrying on under its own momentum.
pub(crate) struct Fling {
    offset: RwSignal<f32>,
    /// Where it may travel between, read at each step: rows arriving above the view move both the offset and how far it may go.
    room: Box<dyn Fn() -> (f32, f32)>,
    velocity: Cell<f32>,
    last: Cell<Instant>,
    stopped: Cell<bool>,
}

impl Fling {
    /// Starts `offset` moving at `velocity` logical pixels a second, within what `room` says.
    ///
    /// `None` where there is nothing to carry: too slow to mean anything, or already against the edge it is heading for.
    pub(crate) fn start(
        offset: RwSignal<f32>,
        velocity: f32,
        room: impl Fn() -> (f32, f32) + 'static,
    ) -> Option<Rc<Self>> {
        let bounds = room();
        if velocity.abs() < MIN_VELOCITY || bounds.1 <= bounds.0 {
            return None;
        }
        let at = offset.peek();
        if (velocity < 0.0 && at <= bounds.0) || (velocity > 0.0 && at >= bounds.1) {
            return None;
        }
        let fling = Rc::new(Self {
            offset,
            room: Box::new(room),
            velocity: Cell::new(velocity),
            last: Cell::new(reactive_core::thread_clock_now()),
            stopped: Cell::new(false),
        });
        let id = motion_core::next_id();
        motion_core::register(
            id,
            Rc::downgrade(&fling) as std::rc::Weak<dyn motion_core::Tickable>,
        );
        Some(fling)
    }

    /// Ends it where it stands. What stops a fling is a hand on the screen, and the offset it had reached is the offset it keeps.
    pub(crate) fn stop(&self) {
        self.stopped.set(true);
    }
}

impl motion_core::Tickable for Fling {
    fn tick(&self, now: Instant, scale: f32) {
        if self.stopped.get() {
            return;
        }
        if scale <= 0.0 {
            self.finish();
            return;
        }
        let last = self.last.replace(now);
        let seconds = now.duration_since(last).as_secs_f32() * scale;
        if seconds <= 0.0 {
            return;
        }
        let velocity = self.velocity.get();
        let moved = self.offset.peek() + velocity * seconds;
        let clamped = self.within_room(moved);
        self.offset.set(clamped);
        // Meeting the end stops it, rather than pressing on against a bound it cannot pass.
        if clamped != moved {
            self.stopped.set(true);
            return;
        }
        let remaining = velocity * RETAINED_PER_SECOND.powf(seconds);
        self.velocity.set(remaining);
        if remaining.abs() < STOP_VELOCITY {
            self.stopped.set(true);
        }
    }

    fn is_settled(&self) -> bool {
        self.stopped.get()
    }

    fn reducible(&self) -> bool {
        false
    }
}

impl Fling {
    fn within_room(&self, to: f32) -> f32 {
        let (lowest, highest) = (self.room)();
        to.clamp(lowest, highest.max(lowest))
    }

    /// Lands where the decay would have stopped it, for a zero time scale.
    fn finish(&self) {
        let rest = self.within_room(self.offset.peek() + decay_travel(self.velocity.get()));
        self.offset.set(rest);
        self.stopped.set(true);
    }
}

/// The distance a velocity decaying by `RETAINED_PER_SECOND` covers before it falls to `STOP_VELOCITY`, signed as the velocity is.
fn decay_travel(velocity: f32) -> f32 {
    (velocity - STOP_VELOCITY.copysign(velocity)) / -RETAINED_PER_SECOND.ln()
}

/// How far a fling started at `velocity` logical pixels a second would carry an offset with nothing in its way, signed as the velocity is: nothing for a gesture too slow to be one.
pub(crate) fn coast(velocity: f32) -> f32 {
    match velocity.abs() < MIN_VELOCITY {
        true => 0.0,
        false => decay_travel(velocity),
    }
}

#[cfg(test)]
#[path = "fling.test.rs"]
mod tests;

/// One scroll offset easing to the place it comes to rest at, over a set time: a snap point it was let go of near, thrown toward or asked for.
///
/// Unlike a [`Glide`], which closes a fraction of what is left every frame, it arrives when its time is up, so a scroll comes to rest at a snap point over the theme's pace as a panel settles at one.
pub(crate) struct Settle {
    offset: RwSignal<f32>,
    from: Cell<f32>,
    to: Cell<f32>,
    seconds: f32,
    elapsed: Cell<f32>,
    last: Cell<Instant>,
    stopped: Cell<bool>,
}

impl Settle {
    /// Eases `offset` to `to` over `duration`. `None` when it is already there.
    pub(crate) fn start(offset: RwSignal<f32>, to: f32, duration: Duration) -> Option<Rc<Self>> {
        let from = offset.peek();
        if (to - from).abs() < GLIDE_EPSILON {
            return None;
        }
        let settle = Rc::new(Self {
            offset,
            from: Cell::new(from),
            to: Cell::new(to),
            seconds: duration.as_secs_f32(),
            elapsed: Cell::new(0.0),
            last: Cell::new(reactive_core::thread_clock_now()),
            stopped: Cell::new(false),
        });
        motion_core::register(
            motion_core::next_id(),
            Rc::downgrade(&settle) as std::rc::Weak<dyn motion_core::Tickable>,
        );
        Some(settle)
    }

    /// Where it is taking the offset.
    pub(crate) fn target(&self) -> f32 {
        self.to.get()
    }

    /// Moves where it started and where it is taking the offset `by` px, and the offset with them, so it carries on at the same point of its way toward a place the layout moved: the content moved under it, and the view goes with it.
    pub(crate) fn shift(&self, by: f32) {
        self.from.set(self.from.get() + by);
        self.to.set(self.to.get() + by);
        self.offset.set(self.offset.peek() + by);
    }

    /// Whether it is still on its way.
    pub(crate) fn moving(&self) -> bool {
        !self.stopped.get()
    }

    /// Ends it where it stands, for a hand on the screen or a gesture that is now in charge of the offset.
    pub(crate) fn stop(&self) {
        self.stopped.set(true);
    }
}

impl motion_core::Tickable for Settle {
    fn tick(&self, now: Instant, scale: f32) {
        if self.stopped.get() {
            return;
        }
        let last = self.last.replace(now);
        let elapsed = self.elapsed.get() + now.duration_since(last).as_secs_f32() * scale.max(0.0);
        self.elapsed.set(elapsed);
        let along = match scale <= 0.0 || self.seconds <= 0.0 {
            true => 1.0,
            false => (elapsed / self.seconds).min(1.0),
        };
        // Stopped before the last write, so whoever follows the offset sees it arrive rather than still moving.
        if along >= 1.0 {
            self.stopped.set(true);
        }
        let eased = motion_core::Easing::EaseOut.apply(along);
        let (from, to) = (self.from.get(), self.to.get());
        self.offset.set(from + (to - from) * eased);
    }

    fn is_settled(&self) -> bool {
        self.stopped.get()
    }
}

/// How much of the distance left is still uncovered after one second.
///
/// A notch lands in about a tenth of a second, which is roughly what a browser takes and is short enough that the movement reads as the wheel's own rather than as the list lagging behind it.
const GLIDE_REMAINING_PER_SECOND: f32 = 1e-9;

/// Under half a pixel from the target is arrived.
const GLIDE_EPSILON: f32 = 0.5;

/// One scroll offset easing toward where a wheel asked it to be.
///
/// The opposite problem to a [`Fling`], and the reason they are different types rather than one: a notch says exactly how far to go and nothing about how fast, so this knows its destination from the start and a fling never does. What it borrows is the frame clock — a wheel that jumps its whole notch in one frame gives no sense of which way the content went, which is why every desktop platform animates the gap.
pub(crate) struct Glide {
    offset: RwSignal<f32>,
    target: Cell<f32>,
    last: Cell<Instant>,
    stopped: Cell<bool>,
}

impl Glide {
    /// Eases `offset` to `target`, clamped into `bounds`.
    pub(crate) fn start(
        offset: RwSignal<f32>,
        target: f32,
        bounds: (f32, f32),
    ) -> Option<Rc<Self>> {
        let target = target.clamp(bounds.0, bounds.1);
        if (target - offset.peek()).abs() < GLIDE_EPSILON {
            return None;
        }
        let glide = Rc::new(Self {
            offset,
            target: Cell::new(target),
            last: Cell::new(reactive_core::thread_clock_now()),
            stopped: Cell::new(false),
        });
        motion_core::register(
            motion_core::next_id(),
            Rc::downgrade(&glide) as std::rc::Weak<dyn motion_core::Tickable>,
        );
        Some(glide)
    }

    /// Adds another notch to what this one is already covering, and says whether it could take it.
    ///
    /// Turning the wheel again mid-glide means *further*, not *instead*: restarting from where the content happens to have reached loses the ground the first notch had not covered yet, so a fast series of notches would travel less than the same notches turned slowly.
    pub(crate) fn extend(&self, delta: f32, bounds: (f32, f32)) -> bool {
        if self.stopped.get() {
            return false;
        }
        self.target
            .set((self.target.get() + delta).clamp(bounds.0, bounds.1));
        true
    }

    /// Ends it where it stands, for a gesture or a jump that is now in charge of this offset.
    pub(crate) fn stop(&self) {
        self.stopped.set(true);
    }
}

impl motion_core::Tickable for Glide {
    fn tick(&self, now: Instant, scale: f32) {
        if self.stopped.get() {
            return;
        }
        if scale <= 0.0 {
            self.offset.set(self.target.get());
            self.stopped.set(true);
            return;
        }
        let last = self.last.replace(now);
        let seconds = now.duration_since(last).as_secs_f32() * scale;
        if seconds <= 0.0 {
            return;
        }
        let target = self.target.get();
        let at = self.offset.peek();
        let remaining = (target - at) * GLIDE_REMAINING_PER_SECOND.powf(seconds);
        if remaining.abs() < GLIDE_EPSILON {
            self.offset.set(target);
            self.stopped.set(true);
            return;
        }
        self.offset.set(target - remaining);
    }

    fn is_settled(&self) -> bool {
        self.stopped.get()
    }
}

#[cfg(test)]
#[path = "fling.glide.test.rs"]
mod glide_tests;
