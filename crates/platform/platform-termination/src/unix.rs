//! The signals that ask a process to end.

use std::ffi::c_int;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::flag;
use signal_hook::iterator::Signals;

use crate::OnRequest;

const ENDING: [c_int; 3] = [SIGHUP, SIGINT, SIGTERM];

/// A signal's handler is the process's, so what stands behind it is too.
static TAKEN: OnceLock<Option<Arc<Taken>>> = OnceLock::new();

struct Taken {
    /// Whether nothing watches, so every signal does what it does by default.
    is_idle: Arc<AtomicBool>,
    /// Whether SIGINT or SIGTERM came since the watch began.
    is_asked: Arc<AtomicBool>,
    on_request: Mutex<Option<OnRequest>>,
}

pub(crate) fn begin(on_request: OnRequest) {
    let taken = TAKEN.get_or_init(|| {
        take().unwrap_or_else(|e| {
            tracing::warn!("could not listen for the signals that end the process: {e}");
            None
        })
    });
    if let Some(taken) = taken {
        *taken.lock() = Some(on_request);
        taken.is_asked.store(false, Ordering::SeqCst);
        taken.is_idle.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn end(watched: &OnRequest) {
    let Some(Some(taken)) = TAKEN.get() else {
        return;
    };
    let mut on_request = taken.lock();
    if on_request
        .as_ref()
        .is_some_and(|on_request| Arc::ptr_eq(on_request, watched))
    {
        taken.is_idle.store(true, Ordering::SeqCst);
        *on_request = None;
    }
}

/// Handles every signal of [`ENDING`] nobody else does, or answers `None` when somebody does each.
fn take() -> io::Result<Option<Arc<Taken>>> {
    let mut signals = Vec::new();
    for signal in ENDING {
        if does_its_default(signal)? {
            signals.push(signal);
        }
    }
    if signals.is_empty() {
        return Ok(None);
    }
    let taken = Arc::new(Taken {
        is_idle: Arc::new(AtomicBool::new(true)),
        is_asked: Arc::new(AtomicBool::new(false)),
        on_request: Mutex::new(None),
    });
    for &signal in &signals {
        flag::register_conditional_default(signal, taken.is_idle.clone())?;
        if signal != SIGHUP {
            // Handlers run in the order they were registered in, so the first signal finds the flag down.
            flag::register_conditional_default(signal, taken.is_asked.clone())?;
            flag::register(signal, taken.is_asked.clone())?;
        }
    }
    let mut arriving = Signals::new(&signals)?;
    let telling = taken.clone();
    std::thread::Builder::new()
        .name("telar-termination".into())
        .spawn(move || {
            for _ in arriving.forever() {
                telling.tell();
            }
        })?;
    Ok(Some(taken))
}

fn does_its_default(signal: c_int) -> io::Result<bool> {
    let mut handled = std::mem::MaybeUninit::<libc::sigaction>::uninit();
    // SAFETY: a null action changes nothing, and the one in force is written to `handled` where the call succeeds.
    let in_force = unsafe {
        if libc::sigaction(signal, std::ptr::null(), handled.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        handled.assume_init().sa_sigaction
    };
    Ok(in_force == libc::SIG_DFL)
}

impl Taken {
    fn lock(&self) -> MutexGuard<'_, Option<OnRequest>> {
        self.on_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self) {
        let on_request = self.lock().clone();
        if let Some(on_request) = on_request {
            on_request();
        }
    }
}

#[cfg(test)]
#[path = "unix.test.rs"]
mod tests;
