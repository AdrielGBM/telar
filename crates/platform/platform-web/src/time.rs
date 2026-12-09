//! The page's time, which [`WebWindow::now`](crate::WebWindow) reads, and where a DOM event's own stamp falls on it.

use std::cell::Cell;
use std::time::Duration;

use web_time::Instant;

use crate::dom;

reactive_local::dropless_thread_local! {
    static ORIGIN: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// When `event` happened, on the timeline of [`WebWindow::now`](crate::WebWindow): its `timeStamp`, which the browser takes as the hand acts, so events a busy page delivers together keep the spacing they were made with.
pub(crate) fn event_instant(event: &web_sys::Event) -> Instant {
    page_origin() + Duration::from_secs_f64(event.time_stamp().max(0.0) / 1_000.0)
}

/// The instant the page's time origin is: what `performance.now()` and an event's `timeStamp` count from. Read once, so the time between two stamps is exact.
fn page_origin() -> Instant {
    ORIGIN.with(|origin| {
        if let Some(at) = origin.get() {
            return at;
        }
        // The page's time first and the instant after it, so the instant is never the earlier of the two and the subtraction cannot underflow.
        let page = dom::window()
            .performance()
            .map_or(0.0, |performance| performance.now());
        let now = Instant::now();
        let at = now
            .checked_sub(Duration::from_secs_f64(page / 1_000.0))
            .unwrap_or(now);
        origin.set(Some(at));
        at
    })
}
