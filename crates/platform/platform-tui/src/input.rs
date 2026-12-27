//! The thread that reads what the terminal sends.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use crossterm::event::Event;

use crate::platform::Woken;

/// How long the thread waits for input before looking whether it is still wanted.
const STOP_POLL: Duration = Duration::from_millis(30);
/// How long the end of the thread is waited for, several times what it takes to see that it is not wanted.
const STOP_WAIT: Duration = Duration::from_millis(150);

/// Reads the terminal and wakes the loop with each event, until it is dropped.
///
/// On a thread of its own because crossterm never returns from waiting on a terminal that closed: it reads the end of it over and over, and the loop has to end there.
pub(crate) struct InputReader {
    is_wanted: Arc<AtomicBool>,
    /// Closed as the thread ends.
    running: Receiver<()>,
}

impl InputReader {
    pub(crate) fn start(wake: Sender<Woken>) -> Self {
        let is_wanted = Arc::new(AtomicBool::new(true));
        let (ended, running) = mpsc::channel();
        let wanted = is_wanted.clone();
        std::thread::spawn(move || {
            let _ended: Sender<()> = ended;
            while wanted.load(Ordering::Relaxed) {
                let woken = match next_event() {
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
