//! Whether the system asks the process to end, for the platforms that run as a process of their own on a desktop system.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

use std::sync::Arc;

#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(unix)]
use unix as system;
#[cfg(target_os = "windows")]
use windows as system;

/// Listens until it is dropped, which says the process has done what it had to before ending.
#[must_use = "dropping it stops listening"]
pub struct Watch(OnRequest);

/// Calls `on_request` each time the system asks the process to end while the returned [`Watch`] lives, from a thread of its own, where it only has to wake whoever ends the process.
///
/// On Unix that is SIGHUP, SIGINT and SIGTERM, each only where it still does what it does by default as the first watch begins: one the program handles, or was started ignoring as `nohup` starts it, is left as it is. A second SIGINT or SIGTERM ends the process at once, as either does by default, and so does any of the three once nothing watches. A second SIGHUP does not: a terminal that closes sends one through its shell and another by itself.
///
/// On Windows it is Ctrl+C and Ctrl+Break, the second of which ends the process at once, the console closing, and the session ending. Windows ends the process as soon as it was told of the last two, so the system is kept waiting until the watch is dropped.
///
/// One watch at a time: a second one takes the place of the first.
pub fn watch(on_request: impl Fn() + Send + Sync + 'static) -> Watch {
    let on_request: OnRequest = Arc::new(on_request);
    system::begin(on_request.clone());
    Watch(on_request)
}

impl Drop for Watch {
    fn drop(&mut self) {
        system::end(&self.0);
    }
}

type OnRequest = Arc<dyn Fn() + Send + Sync>;
