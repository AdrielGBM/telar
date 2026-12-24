//! [`run_on_worker`]: work that may block, as a future.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};
use std::thread;

use super::answer::{Answered, pair};
use super::{accepts_tasks, dispatch};

/// Tells the work of a [`run_on_worker`] that nobody waits for it any more, for work long enough to stop on the way.
#[derive(Clone)]
pub struct Canceled(Arc<AtomicBool>);

impl Canceled {
    /// Whether the future was dropped. Nothing interrupts the work: it goes on until it looks here and returns, and what it answers is then discarded.
    pub fn is_canceled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a [`run_on_worker`] answers with. Dropping it tells the work to stop, and work no worker has taken yet never runs.
#[must_use = "dropping the future gives up on the work"]
pub struct WorkerFuture<T> {
    answered: Answered<thread::Result<T>>,
    canceled: Canceled,
}

impl<T> Future for WorkerFuture<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        match ready!(Pin::new(&mut self.answered).poll(context)) {
            Ok(Ok(value)) => Poll::Ready(value),
            Ok(Err(payload)) => resume_unwind(payload),
            // Work is let go of unrun only as every task ends, this future's own among them.
            Err(_) => Poll::Pending,
        }
    }
}

impl<T> Drop for WorkerFuture<T> {
    fn drop(&mut self) {
        self.canceled.0.store(true, Ordering::Relaxed);
    }
}

/// Runs `work` on a background thread that it may block, starting now, and answers with what it returns: what a [`spawn_future`](crate::spawn_future) awaits for a query, a file, a blocking client.
///
/// ```ignore
/// spawn_future(run_on_worker(|_| read_index()), move |index| rows.set(index));
/// ```
///
/// Unlike [`spawn_task`](crate::spawn_task)'s, the work is given up with the future: it never runs if no worker had taken it, and is told through [`Canceled`] if one had. A panic in it is raised again where the future is awaited.
///
/// In a browser there are no workers: the work runs on the page's own thread, which it freezes until it returns. Compute there, and wait with a future of the browser's own or an [`answer`](crate::answer).
pub fn run_on_worker<T: Send + 'static>(
    work: impl FnOnce(&Canceled) -> T + Send + 'static,
) -> WorkerFuture<T> {
    let (sender, answered) = pair();
    let canceled = Canceled(Arc::new(AtomicBool::new(false)));
    let told = canceled.clone();
    if accepts_tasks() {
        let job = Box::new(move || {
            if !told.is_canceled() {
                sender.send(catch_unwind(AssertUnwindSafe(|| work(&told))));
            }
        });
        dispatch(job, None);
    }
    WorkerFuture { answered, canceled }
}
