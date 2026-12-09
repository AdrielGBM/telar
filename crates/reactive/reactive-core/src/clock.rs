//! The UI thread's clock: the one time that timers come due against, animations integrate over and gestures are timed by.
//!
//! Nothing here reads the wall. The clock stands still until its driver moves it: in a running application the platform's runner, with [`advance_clock_to`] from its own time source before it hands the app an event or a frame; in a test or a play, the test or the play, with [`advance_clock`] and [`advance_surface_clock`]. A stall of the machine therefore moves nothing a scripted gesture reads, and the same code runs under either driver.
//!
//! Every surface reads the thread's clock plus a lead of its own, zero until [`advance_surface_clock`] moves that surface alone, as a preview's play drives its canvas beside the copy a check replays it on.
//!
//! An event is timed by when it happened rather than when it is handled: [`during_event`] holds the platform's stamp for [`event_time`] while the event is handled, so a burst a stalled loop delivers at once keeps the spacing the hand gave it.

use std::time::Duration;

use rustc_hash::FxHashMap;
use web_time::Instant;

use crate::runtime::{SurfaceHandle, current_surface};

#[derive(Default)]
struct Clock {
    /// `None` until first read, when it starts at the moment the thread read it: an instant only has meaning against another, so where it starts is arbitrary and only how it moves matters.
    now: Option<Instant>,
    leads: FxHashMap<SurfaceHandle, Duration>,
    /// When the event being handled happened, on the thread's clock; `None` outside an event.
    event: Option<Instant>,
}

impl Clock {
    fn thread_now(&mut self) -> Instant {
        *self.now.get_or_insert_with(Instant::now)
    }

    fn lead_of(&self, surface: Option<SurfaceHandle>) -> Duration {
        surface
            .and_then(|surface| self.leads.get(&surface).copied())
            .unwrap_or_default()
    }

    fn now_on(&mut self, surface: Option<SurfaceHandle>) -> Instant {
        self.thread_now() + self.lead_of(surface)
    }
}

crate::dropless_thread_local! {
    static CLOCK: released Clock = Clock::default();
}

/// The active surface's time: the thread's clock plus that surface's lead. What a wait scheduled now counts from and what a gesture on the surface is timed by.
pub fn clock_now() -> Instant {
    let surface = current_surface();
    CLOCK.with(|clock| clock.borrow_mut().now_on(surface))
}

/// The thread's own time, which every surface's clock is read against and the motion engine integrates over: animations are the thread's, ticked once for every surface.
pub fn thread_clock_now() -> Instant {
    CLOCK.with(|clock| clock.borrow_mut().thread_now())
}

/// When the event being handled happened, on the active surface's clock: the moment its platform stamped it, so a burst delivered late is timed as the hand made it. Outside an event, [`clock_now`].
pub fn event_time() -> Instant {
    let surface = current_surface();
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        match clock.event {
            Some(at) => at + clock.lead_of(surface),
            None => clock.now_on(surface),
        }
    })
}

/// Runs `handle` as the handling of an event that happened `at` on the thread's clock, which [`event_time`] reads inside it. The clock moves up to `at`, never back: an event stamped before the clock's time leaves the clock where it stands and is still timed by its own stamp.
pub fn during_event<R>(at: Instant, handle: impl FnOnce() -> R) -> R {
    advance_clock_to(at);
    let _outer = EventScope(CLOCK.with(|clock| clock.borrow_mut().event.replace(at)));
    handle()
}

/// Puts back the event time that held before [`during_event`], however `handle` left.
struct EventScope(Option<Instant>);

impl Drop for EventScope {
    fn drop(&mut self) {
        CLOCK.with(|clock| clock.borrow_mut().event = self.0);
    }
}

/// Moves the thread's clock to `at`, the time the runner's own source reads, unless it already stands there or later: the clock never runs backward. The runner calls this before it hands the app an event or a frame. Call [`fire_timers`](crate::fire_timers) afterwards to run what came due.
pub fn advance_clock_to(at: Instant) {
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        let now = clock.thread_now();
        clock.now = Some(now.max(at));
    });
}

/// Moves the thread's clock forward by `by`, for a test or a scripted, windowless drive that lets time pass without waiting it out. Call [`fire_timers`](crate::fire_timers) afterwards to run what came due.
pub fn advance_clock(by: Duration) {
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        let now = clock.thread_now();
        clock.now = Some(now + by);
    });
}

/// Moves the clock of `surface` alone forward by `by`: every wait scheduled while it was the active surface comes due that much sooner, a paused one keeping what it has left, a gesture on it is timed as having taken that much longer, and no other surface's clock moves. For a scripted drive of one surface beside others. Call [`fire_timers`](crate::fire_timers) afterwards to run what came due.
pub fn advance_surface_clock(surface: SurfaceHandle, by: Duration) {
    CLOCK.with(|clock| *clock.borrow_mut().leads.entry(surface).or_default() += by);
}

/// How far `surface`'s clock runs ahead of the thread's; zero for `None`.
pub(crate) fn surface_lead(surface: Option<SurfaceHandle>) -> Duration {
    CLOCK.with(|clock| clock.borrow().lead_of(surface))
}

/// The clock of `surface`, the thread's own for `None`.
pub(crate) fn now_on(surface: Option<SurfaceHandle>) -> Instant {
    CLOCK.with(|clock| clock.borrow_mut().now_on(surface))
}

/// Lets `surface`'s clock go back to the thread's, as its teardown does.
pub(crate) fn forget_surface_clock(surface: SurfaceHandle) {
    CLOCK.with(|clock| clock.borrow_mut().leads.remove(&surface));
}

#[cfg(test)]
#[path = "clock.test.rs"]
mod tests;
