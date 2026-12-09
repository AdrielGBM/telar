//! The time a headless run keeps: it passes only as the run lets it, a frame's worth before each frame, so what a run draws does not depend on how busy the machine running it was.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use web_time::Instant;

/// The time every [`HeadlessWindow`](crate::HeadlessWindow) of a run reads as [`Window::now`](platform_core::Window::now). A clone is another handle on the same time.
#[derive(Clone)]
pub struct HeadlessClock(Arc<Mutex<Instant>>);

impl HeadlessClock {
    /// Time that starts now and stands still until [`advance`](Self::advance) moves it.
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    /// The time this run has let pass so far.
    pub fn now(&self) -> Instant {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets `by` pass, for every window reading this time.
    pub fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) += by;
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
