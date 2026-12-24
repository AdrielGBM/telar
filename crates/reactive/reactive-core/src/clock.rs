//! The UI thread's clock: the one time that timers come due against, animations integrate over and gestures are timed by.
//!
//! Nothing here reads the machine. The clock stands still until its driver moves it: in a running application the platform's runner, with [`advance_clock_to`] from its own time source before it hands the app an event or a frame; in a test or a play, the test or the play, with [`advance_clock`] and [`advance_surface_clock`]. A stall of the machine therefore moves nothing a scripted gesture reads, and the same code runs under either driver.
//!
//! Every surface reads the thread's clock plus a lead of its own and of the surfaces it is [nested in](nest_surface_clock), zero until [`advance_surface_clock`] moves that surface alone, as a preview's play drives its canvas beside the copy a check replays it on.
//!
//! Beside it goes the wall clock, [`wall_now`], moved by the same drivers: the time of day, for what has to count the hours a machine sleeps through, which the UI thread's clock may not. [`Moment`] reads both, for asking how old something is.
//!
//! An event is timed by when it happened rather than when it is handled: [`during_event`] holds the platform's stamp for [`event_time`] while the event is handled, so a burst a stalled loop delivers at once keeps the spacing the hand gave it.

use std::time::Duration;

use rustc_hash::FxHashMap;
use web_time::{Instant, SystemTime};

use crate::runtime::{SurfaceHandle, current_surface};

/// The date a scripted run starts at, where the wall clock stands until something drives it: noon UTC on 2024-03-15, the day the system preferences of such a run name as today.
pub fn scripted_date() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_710_504_000)
}

#[derive(Default)]
struct Clock {
    /// `None` until first read, when it starts at the moment the thread read it: an instant only has meaning against another, so where it starts is arbitrary and only how it moves matters.
    now: Option<Instant>,
    /// `None` until something moves it, when it stands at [`scripted_date`].
    wall: Option<SystemTime>,
    leads: FxHashMap<SurfaceHandle, Duration>,
    /// The surface each nested one is in, for as long as the nested one lives.
    around: FxHashMap<SurfaceHandle, SurfaceHandle>,
    /// When the event being handled happened, on the thread's clock; `None` outside an event.
    event: Option<Instant>,
}

impl Clock {
    fn thread_now(&mut self) -> Instant {
        *self.now.get_or_insert_with(Instant::now)
    }

    /// `surface` and every surface it is nested in, innermost first.
    fn outward(&self, surface: Option<SurfaceHandle>) -> impl Iterator<Item = SurfaceHandle> {
        std::iter::successors(surface, |inner| self.around.get(inner).copied())
    }

    fn lead_of(&self, surface: Option<SurfaceHandle>) -> Duration {
        self.outward(surface)
            .filter_map(|surface| self.leads.get(&surface))
            .sum()
    }

    fn thread_wall(&self) -> SystemTime {
        self.wall.unwrap_or_else(scripted_date)
    }

    /// Moves the thread's clock to `at`, never back.
    fn catch_up(&mut self, at: Instant) {
        self.now = Some(self.thread_now().max(at));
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

/// The time of day, on the active surface's clock: the machine's own from the moment an application starts, which its user may set back, and in a test, a run without a window or a page written ahead of time a fixed date that moves only as the clock is moved. What is written down to be read in another run, and what counts a night the machine slept through; anything that waits or animates counts on [`clock_now`]. [`Moment`] tells the age of something by both.
pub fn wall_now() -> SystemTime {
    let surface = current_surface();
    CLOCK.with(|clock| {
        let clock = clock.borrow();
        clock.thread_wall() + clock.lead_of(surface)
    })
}

/// When something happened, on the active surface's clock and on the wall's, to ask later how long ago that was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    clock: Instant,
    wall: SystemTime,
}

impl Moment {
    /// This moment.
    pub fn now() -> Self {
        Self {
            clock: clock_now(),
            wall: wall_now(),
        }
    }

    /// How long ago it was, by whichever clock says more: the UI thread's may stand still while the machine sleeps, and the wall's may be set back, which counts as no time passed.
    pub fn elapsed(&self) -> Duration {
        let by_wall = wall_now().duration_since(self.wall).unwrap_or_default();
        clock_now()
            .saturating_duration_since(self.clock)
            .max(by_wall)
    }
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
    CLOCK.with(|clock| clock.borrow_mut().catch_up(at));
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

/// Moves the thread's clock to `at` and its wall clock to `wall`, the times the runner's own sources read. The clock never runs backward: one that already stands at `at` or later stays where it is. The wall clock goes wherever the machine's was set. The runner calls this before it hands the app an event or a frame. Call [`fire_timers`](crate::fire_timers) afterwards to run what came due.
pub fn advance_clock_to(at: Instant, wall: SystemTime) {
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        clock.catch_up(at);
        clock.wall = Some(wall);
    });
}

/// Moves the thread's clock and its wall clock forward by `by`, for a test or a scripted, windowless drive that lets time pass without waiting it out. Call [`fire_timers`](crate::fire_timers) afterwards to run what came due.
pub fn advance_clock(by: Duration) {
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        let now = clock.thread_now();
        clock.now = Some(now + by);
        clock.wall = Some(clock.thread_wall() + by);
    });
}

/// Makes `inner` a surface shown inside `outer`, whose clock it follows: moving `outer`'s moves `inner`'s with it, and moving `inner`'s leaves `outer`'s where it is. The surface layer calls this as it makes one inside another.
pub fn nest_surface_clock(inner: SurfaceHandle, outer: SurfaceHandle) {
    CLOCK.with(|clock| clock.borrow_mut().around.insert(inner, outer));
}

/// Whether `surface` is `outer` or nested in it, at any depth.
pub(crate) fn is_within(surface: Option<SurfaceHandle>, outer: SurfaceHandle) -> bool {
    CLOCK.with(|clock| clock.borrow().outward(surface).any(|at| at == outer))
}

/// Moves the clock of `surface` and of those [nested in it](nest_surface_clock) alone forward by `by`: every wait scheduled while one of them was the active surface comes due that much sooner, a paused one keeping what it has left, a gesture on it is timed as having taken that much longer, and no other surface's clock moves. For a scripted drive of one surface beside others. Call [`fire_timers`](crate::fire_timers) afterwards to run what came due.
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
    CLOCK.with(|clock| {
        let mut clock = clock.borrow_mut();
        clock.leads.remove(&surface);
        clock.around.remove(&surface);
    });
}

#[cfg(test)]
#[path = "clock.test.rs"]
mod tests;
