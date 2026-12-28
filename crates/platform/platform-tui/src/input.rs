//! The thread that reads what the terminal sends.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::platform::Woken;
use crate::term;

/// How long the thread waits for input before looking whether it is still wanted.
const STOP_POLL: Duration = Duration::from_millis(30);
/// How long the end of the thread is waited for, several times what it takes to see that it is not wanted.
const STOP_WAIT: Duration = Duration::from_millis(150);

/// How long a loop with two presses of Ctrl+C to answer has before it is taken for hung.
const HANG: Duration = Duration::from_millis(500);
/// How a process ended by Ctrl+C exits.
const INTERRUPTED: i32 = 130;

/// The presses of Ctrl+C the loop has answered, of those the thread has read.
#[derive(Clone, Default)]
pub(crate) struct QuitsAnswered(Arc<AtomicUsize>);

impl QuitsAnswered {
    pub(crate) fn answer(&self, presses: usize) {
        self.0.fetch_add(presses, Ordering::Relaxed);
    }
}

/// Ends the process for a person who asks twice and whose application answers neither: in raw mode Ctrl+C is a key like any other, which a loop that hangs never reads.
struct WayOut {
    answered: QuitsAnswered,
    pressed: usize,
    unanswered_since: Option<Instant>,
}

impl WayOut {
    fn heard(&mut self, event: Option<&Event>) {
        self.pressed +=
            usize::from(event.is_some_and(|event| is_ctrl_c(event, KeyEventKind::Press)));
        let is_asked_twice = self.pressed >= self.answered.0.load(Ordering::Relaxed) + 2;
        self.unanswered_since =
            is_asked_twice.then(|| self.unanswered_since.unwrap_or_else(Instant::now));
        if self
            .unanswered_since
            .is_some_and(|since| since.elapsed() > HANG)
        {
            term::restore();
            std::process::exit(INTERRUPTED);
        }
    }
}

fn is_ctrl_c(event: &Event, as_kind: KeyEventKind) -> bool {
    matches!(
        event,
        Event::Key(KeyEvent { code: KeyCode::Char('c'), modifiers, kind, .. })
            if modifiers.contains(KeyModifiers::CONTROL) && *kind == as_kind
    )
}

/// Reads the terminal and wakes the loop with each event, until it is dropped.
///
/// On a thread of its own because crossterm never returns from waiting on a terminal that closed: it reads the end of it over and over, and the loop has to end there.
pub(crate) struct InputReader {
    is_wanted: Arc<AtomicBool>,
    /// Closed as the thread ends.
    running: Receiver<()>,
}

impl InputReader {
    /// With `quits`, Ctrl+C asks the application to close, once however long it is held down.
    pub(crate) fn start(wake: Sender<Woken>, quits: Option<QuitsAnswered>) -> Self {
        let is_wanted = Arc::new(AtomicBool::new(true));
        let (ended, running) = mpsc::channel();
        let wanted = is_wanted.clone();
        let mut way_out = quits.map(|answered| WayOut {
            answered,
            pressed: 0,
            unanswered_since: None,
        });
        std::thread::spawn(move || {
            let _ended: Sender<()> = ended;
            while wanted.load(Ordering::Relaxed) {
                let next = next_event();
                if let Some(way_out) = &mut way_out {
                    let event = next.as_ref().ok().and_then(Option::as_ref);
                    way_out.heard(event);
                    if event.is_some_and(|event| is_ctrl_c(event, KeyEventKind::Repeat)) {
                        continue;
                    }
                }
                let woken = match next {
                    Ok(None) => continue,
                    Ok(Some(event)) => Woken::Input(event),
                    Err(e) => Woken::InputFailed(e),
                };
                let has_failed = matches!(woken, Woken::InputFailed(_));
                if wake.send(woken).is_err() || has_failed {
                    return;
                }
            }
        });
        Self { is_wanted, running }
    }
}

fn next_event() -> io::Result<Option<Event>> {
    if crossterm::event::poll(STOP_POLL)? {
        crossterm::event::read().map(Some)
    } else {
        Ok(None)
    }
}

impl Drop for InputReader {
    /// Waits for the thread, so nothing typed after the application ended is taken from whoever reads the terminal next, unless the terminal closed and the thread cannot end.
    fn drop(&mut self) {
        self.is_wanted.store(false, Ordering::Relaxed);
        let _ = self.running.recv_timeout(STOP_WAIT);
    }
}
