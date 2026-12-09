//! How many presses in a row a press is: counted once, as the press arrives, for every box that hears it.

use std::cell::Cell;
use std::time::Duration;

use platform_core::{Event, PointerButton, PressCount, TAP_SLOP};
use web_time::Instant;

/// The longest gap between two presses that still makes the second one more press of the same run: a double press, then a triple.
const DOUBLE_PRESS: Duration = Duration::from_millis(400);

reactive_core::dropless_thread_local! {
    static COUNTER: Cell<PressCounter> = const { Cell::new(PressCounter { last: None }) };
}

/// Tells a press the platform left uncounted how many presses in a row it is, as the presses happened ([`reactive_core::event_time`]): one more than the press before it when that was of the same button, within [`TAP_SLOP`] of it and no longer than the double-press interval ago, and otherwise 1. A press the platform counted keeps its count, which honors the interval the person set for their system. The runner calls this for every event before anything hears it; anything but a press is left as it is.
pub fn count_press(event: &mut Event) {
    if let Event::PointerPressed {
        x,
        y,
        button,
        count,
        ..
    } = event
    {
        let press = Press {
            at: reactive_core::event_time(),
            x: *x,
            y: *y,
            button: *button,
        };
        let counted = COUNTER.with(|cell| {
            let mut counter = cell.get();
            let counted = counter.count(press, *count);
            cell.set(counter);
            counted
        });
        *count = Some(counted);
    }
}

#[derive(Clone, Copy)]
struct Press {
    at: Instant,
    x: f64,
    y: f64,
    button: PointerButton,
}

impl Press {
    fn follows(&self, earlier: &Press) -> bool {
        self.button == earlier.button
            && self.at.saturating_duration_since(earlier.at) <= DOUBLE_PRESS
            && (self.x - earlier.x).hypot(self.y - earlier.y) <= f64::from(TAP_SLOP)
    }
}

#[derive(Clone, Copy, Default)]
struct PressCounter {
    last: Option<(Press, PressCount)>,
}

impl PressCounter {
    fn count(&mut self, press: Press, reported: Option<PressCount>) -> PressCount {
        let count = reported.unwrap_or_else(|| match self.last {
            Some((earlier, count)) if press.follows(&earlier) => count.next(),
            _ => PressCount::ONE,
        });
        self.last = Some((press, count));
        count
    }
}

/// The run of presses one box has taken: a press continues the box's run only where the press before it in the window's run landed on the box too, so a press beside the box and one on it never make a double press of it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PressRun {
    last: Option<(PressCount, PressCount)>,
}

impl PressRun {
    /// Takes a press the window counted as `count` and answers how many presses in a row it is on this box. A press no runner counted, handed straight to the box, starts a run.
    pub(crate) fn take(&mut self, count: Option<PressCount>) -> PressCount {
        let count = count.unwrap_or(PressCount::ONE);
        let here = match self.last {
            Some((window, here)) if window.next() == count => here.next(),
            _ => PressCount::ONE,
        };
        self.last = Some((count, here));
        here
    }
}

#[cfg(test)]
#[path = "press_count.test.rs"]
mod tests;
