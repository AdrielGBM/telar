//! [`wait`]: a stretch of time, as a future.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use crate::timer::{Timer, run_after_outlasting_surface};

#[derive(Default)]
struct Shared {
    is_over: Cell<bool>,
    waker: RefCell<Option<Waker>>,
}

struct Wait {
    shared: Rc<Shared>,
    _timer: Timer,
}

impl Future for Wait {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        if self.shared.is_over.get() {
            return Poll::Ready(());
        }
        *self.shared.waker.borrow_mut() = Some(context.waker().clone());
        Poll::Pending
    }
}

/// Resolves once `delay` has passed, counted from this call on the clock [`run_after`](crate::run_after) waits on, which a test moves with [`advance_clock`](crate::advance_clock). For a [`spawn_future`](crate::spawn_future) to await between two steps: a pause before a retry, a search that starts once the typing rests.
pub fn wait(delay: Duration) -> impl Future<Output = ()> + 'static {
    let shared = Rc::new(Shared::default());
    let ringing = Rc::clone(&shared);
    Wait {
        shared,
        _timer: run_after_outlasting_surface(delay, move || {
            ringing.is_over.set(true);
            let waker = ringing.waker.take();
            if let Some(waker) = waker {
                waker.wake();
            }
        }),
    }
}
