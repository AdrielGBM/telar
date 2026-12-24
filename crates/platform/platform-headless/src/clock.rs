//! The time a headless run keeps: it passes only as the run lets it, a frame's worth before each frame, so what a run draws does not depend on how busy the machine running it was.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use web_time::{Instant, SystemTime};

/// The time of day a run starts at, noon UTC on the day its system preferences name as today, as a duration since the Unix epoch: where the runtime's wall clock stands before anything drives it.
const WALL_START: Duration = Duration::from_secs(1_710_504_000);

struct Time {
    started: Instant,
    passed: Duration,
}

/// The time every [`HeadlessWindow`](crate::HeadlessWindow) of a run reads as [`Window::now`](platform_core::Window::now). A clone is another handle on the same time.
#[derive(Clone)]
pub struct HeadlessClock(Arc<Mutex<Time>>);

impl HeadlessClock {
    /// Time that starts now and stands still until [`advance`](Self::advance) moves it.
    pub fn new() -> Self {
        Self::starting_at(Instant::now())
    }

    /// Time that starts at `at` and stands still until [`advance`](Self::advance) moves it.
    pub fn starting_at(at: Instant) -> Self {
        Self(Arc::new(Mutex::new(Time {
            started: at,
            passed: Duration::ZERO,
        })))
    }

    fn time(&self) -> MutexGuard<'_, Time> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The time this run has let pass so far.
    pub fn now(&self) -> Instant {
        let time = self.time();
        time.started + time.passed
    }

    /// The date, which is the same at the start of every run and moves as far as [`now`](Self::now) does.
    pub fn wall_now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + WALL_START + self.time().passed
    }

    /// Lets `by` pass, for every window reading this time.
    pub fn advance(&self, by: Duration) {
        self.time().passed += by;
    }
}

impl Default for HeadlessClock {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "clock.test.rs"]
mod tests;
