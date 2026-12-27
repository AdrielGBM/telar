//! [`on_leaving`]: the last moment work is sure to run, told by the platform and not waited for.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::home::Home;
use crate::runtime::{batch_contained, contain, untracked};
use crate::{on_cleanup, owner_in_force};

#[derive(Clone)]
struct Asked {
    home: Home,
    run: Rc<dyn Fn()>,
}

#[derive(Default)]
struct Registry {
    next: u64,
    asked: BTreeMap<u64, Asked>,
    is_telling: bool,
}

crate::dropless_thread_local! {
    static REGISTRY: released Registry = Registry::default();
}

/// Held while what was asked runs.
struct Telling;

impl Telling {
    /// `None` while they are being told already.
    fn begin() -> Option<Self> {
        let was_telling = REGISTRY
            .with(|registry| std::mem::replace(&mut registry.borrow_mut().is_telling, true));
        (!was_telling).then(|| Self)
    }
}

impl Drop for Telling {
    fn drop(&mut self) {
        REGISTRY.with(|registry| registry.borrow_mut().is_telling = false);
    }
}

/// Withdraws what was asked as it drops.
struct Withdrawal(u64);

impl Drop for Withdrawal {
    fn drop(&mut self) {
        let withdrawn = REGISTRY.with(|registry| registry.borrow_mut().asked.remove(&self.0));
        drop(withdrawn);
    }
}

/// Runs `run` each time the application may not run again: its page is hidden or closed, its phone puts it in the background, its last window closes, its process is asked to end, or its library is about to be unloaded. For a write that must land, done inside `run`: nothing waits for a [task](crate::spawn_task) it starts.
///
/// It may run more than once, since a page that was hidden may be shown again, and never while something else of the application is running. It runs in a batch, under the owner and in the surface this was called in, follows nothing it reads, and is asked for until that owner is disposed; asked for [detached](crate::detached), it stays for good. A component that goes earlier is not leaving: [`on_cleanup`] tells of that.
///
/// A process on a desktop system is asked to end by a signal (SIGHUP, SIGINT or SIGTERM), its console closing or the session ending. The runner ends its event loop for it and calls this from there, never from a signal handler, unless the application's configuration leaves those to the program. A process that is killed, asked a second time, or that crashes is not told.
///
/// A [`Pace`](crate::Pace) made with [`AtDisposal::Run`](crate::AtDisposal::Run) runs what it holds then by itself.
///
/// ```
/// use telar_reactive_core::{on_leaving, signal, tell_leaving};
///
/// let draft = signal(String::from("Dear"));
/// let kept = signal(String::new());
/// on_leaving(move || kept.set(draft.get()));
///
/// tell_leaving(); // what the runner calls
/// assert_eq!(kept.get(), "Dear");
/// ```
pub fn on_leaving(run: impl Fn() + 'static) {
    let asked = Asked {
        home: Home::here(),
        run: Rc::new(run),
    };
    let id = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        let id = registry.next;
        registry.next += 1;
        registry.asked.insert(id, asked);
        id
    });
    let withdrawal = Withdrawal(id);
    match owner_in_force() {
        Some(_) => on_cleanup(move || drop(withdrawal)),
        None => std::mem::forget(withdrawal),
    }
}

/// Runs what [`on_leaving`] was handed, in the order it was asked for, and flushes what it wrote before returning. The runner calls this as its platform says the application may not run again, and the host of a library right before it takes that library down. Called again by something it runs, it does nothing more.
pub fn tell_leaving() {
    let Some(_telling) = Telling::begin() else {
        return;
    };
    let asked: Vec<u64> =
        REGISTRY.with(|registry| registry.borrow().asked.keys().copied().collect());
    batch_contained(|panicked| {
        for id in asked {
            // One that ran before it may have withdrawn it.
            let asked = REGISTRY.with(|registry| registry.borrow().asked.get(&id).cloned());
            if let Some(Asked { home, run }) = asked {
                contain(panicked, || home.run(|| untracked(|| run())));
            }
        }
    });
}

#[cfg(test)]
#[path = "leaving.test.rs"]
mod tests;
