//! [`spawn_future`]: a future polled on the UI thread, by the turns that deliver every other task.

use std::future::Future;
use std::panic::Location;
use std::task::{Context, Poll, ready};

use super::Task;
use super::registry::{self, Last};

/// Polls `future` on this thread and runs `on_done` with what it answers, both during a later frame's [`drain_tasks`](crate::drain_tasks): the shape for work that waits rather than computes, on the network, on a timer, on several things one after the other.
///
/// Neither the future nor its answer crosses a thread, so both may hold signal handles and what a browser hands out. It is never polled inside this call, and one that wakes itself as it is polled waits for the next turn, so it cannot hold a frame.
///
/// ```ignore
/// spawn_future(
///     async move {
///         wait(Duration::from_millis(300)).await;
///         run_on_worker(move |_| search(&query)).await
///     },
///     move |rows| results.set(rows),
/// );
/// ```
///
/// The task belongs to the owner in force here, as [`spawn_task`](crate::spawn_task)'s does, and is polled under it. Ending it, by its owner going or by [`Task::cancel`], drops the future where it stands, which is what gives up on whatever it was waiting for. A panic out of a poll goes where one out of `on_done` does.
#[track_caller]
pub fn spawn_future<T: 'static>(
    future: impl Future<Output = T> + 'static,
    on_done: impl FnOnce(T) + 'static,
) -> Task {
    let mut running = Some((Box::pin(future), on_done));
    let poll = move |context: &mut Context<'_>| {
        let Some((future, _)) = &mut running else {
            return Poll::Pending;
        };
        let value = ready!(future.as_mut().poll(context));
        let finished = running.take();
        let last: Last = Box::new(move || {
            if let Some((future, on_done)) = finished {
                drop(future);
                on_done(value);
            }
        });
        Poll::Ready(last)
    };
    Task::named_by(registry::register_future(
        Location::caller(),
        Box::new(poll),
    ))
}

#[cfg(test)]
#[path = "future.test.rs"]
mod tests;
