//! Running a future to its end in a test, which has no runner to hand over what the workers did.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use telar::backend::{drain_tasks, set_task_waker};
use telar::{running_tasks, spawn_future};

/// How many times a worker had something to hand over, whichever test it was for.
static HANDED_OVER: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

fn wait_until(is_over: impl Fn() -> bool) {
    const LONGEST: Duration = Duration::from_secs(30);
    let (count, woken) = &HANDED_OVER;
    let handed_over = || count.lock().unwrap_or_else(PoisonError::into_inner);
    set_task_waker(move || {
        *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        woken.notify_all();
    });
    loop {
        let seen = *handed_over();
        drain_tasks();
        if is_over() {
            return;
        }
        let waited = woken.wait_timeout_while(handed_over(), LONGEST, |now| *now == seen);
        let is_late = waited.unwrap_or_else(PoisonError::into_inner).1.timed_out();
        assert!(!is_late, "nothing is handed over any more");
    }
}

pub(crate) fn outcome<T: 'static>(future: impl Future<Output = T> + 'static) -> T {
    let found = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&found);
    let _running = spawn_future(future, move |value| {
        sink.replace(Some(value));
    });
    wait_until(|| found.borrow().is_some());
    found.take().expect("it was waited for")
}

/// Waits for everything that is still under way.
pub(crate) fn finish() {
    wait_until(|| running_tasks().is_empty());
}
