//! The files a running session names itself in, taken back when it is interrupted: Ctrl-C, a `kill`, or the terminal it runs in closing ends the process without running a destructor, and a file left naming a session that is gone tells the editor, and the next session, that it still runs.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once, PoisonError};

/// The status a shell reports for a command ended by Ctrl-C.
const INTERRUPTED: i32 = 130;

static LEFTOVERS: Leftovers = Leftovers::new();

/// Runs `take_back`, which removes a file the session named itself in or leaves it to whoever wrote it since, if the process is interrupted while the returned hold lives. The first call puts the handler in place, so a command that names no file keeps the default behavior.
pub(crate) fn take_back_on_interrupt(
    take_back: impl FnOnce() + Send + 'static,
) -> TakenBackOnInterrupt {
    let hold = LEFTOVERS.add(Box::new(take_back));
    static HANDLER: Once = Once::new();
    HANDLER.call_once(|| {
        let installed = ctrlc::set_handler(|| {
            LEFTOVERS.take_back_all();
            std::process::exit(INTERRUPTED);
        });
        if let Err(e) = installed {
            eprintln!("[cargo-telar] could not watch for interruptions: {e}");
        }
    });
    hold
}

/// One file to take back on an interruption, until this is dropped by the session that has taken it back itself. Each registration is a hold of its own, even of the same file.
#[must_use = "dropping the hold forgets the file at once"]
pub(crate) struct TakenBackOnInterrupt {
    leftovers: &'static Leftovers,
    hold: u64,
}

impl TakenBackOnInterrupt {
    /// Whether an interruption now would take the file back.
    #[cfg(test)]
    pub(crate) fn is_held(&self) -> bool {
        self.leftovers.holds(self.hold)
    }
}

impl Drop for TakenBackOnInterrupt {
    fn drop(&mut self) {
        self.leftovers.keep(self.hold);
    }
}

type TakeBack = Box<dyn FnOnce() + Send>;

/// The files to take back on an interruption, each as how to take it back, under the hold that registered it.
struct Leftovers {
    held: Mutex<Vec<(u64, TakeBack)>>,
    next: AtomicU64,
}

impl Leftovers {
    const fn new() -> Self {
        Self {
            held: Mutex::new(Vec::new()),
            next: AtomicU64::new(0),
        }
    }

    fn add(&'static self, take_back: TakeBack) -> TakenBackOnInterrupt {
        let hold = self.next.fetch_add(1, Ordering::Relaxed);
        self.held().push((hold, take_back));
        TakenBackOnInterrupt {
            leftovers: self,
            hold,
        }
    }

    fn keep(&self, hold: u64) {
        self.held().retain(|(held, _)| *held != hold);
    }

    fn take_back_all(&self) {
        let held = std::mem::take(&mut *self.held());
        for (_, take_back) in held {
            take_back();
        }
    }

    #[cfg(test)]
    fn holds(&self, hold: u64) -> bool {
        self.held().iter().any(|(held, _)| *held == hold)
    }

    // The handler runs on a thread of its own and must still find the list after a panic elsewhere.
    fn held(&self) -> std::sync::MutexGuard<'_, Vec<(u64, TakeBack)>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "interrupt.test.rs"]
mod tests;
