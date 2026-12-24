//! [`answer`]: a future for what an API hands to a callback of its own.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

enum Slot<T> {
    Waiting(Option<Waker>),
    Sent(T),
    Empty,
}

struct Shared<T>(Mutex<Slot<T>>);

impl<T> Shared<T> {
    // Every change is a single assignment, so a poisoned lock carries no torn state.
    fn lock(&self) -> MutexGuard<'_, Slot<T>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Fills the slot with `outcome` unless it was filled already, and wakes whoever waits for it.
    fn settle(&self, outcome: Slot<T>) {
        let mut slot = self.lock();
        let Slot::Waiting(waiting) = &mut *slot else {
            return;
        };
        let waiting = waiting.take();
        *slot = outcome;
        drop(slot);
        if let Some(waker) = waiting {
            waker.wake();
        }
    }
}

/// The sending end of an [`answer`]. `Send`, so it can go into a callback that fires later, on any thread. Dropping it unsent answers [`Unanswered`].
pub struct AnswerSender<T>(Arc<Shared<T>>);

impl<T> AnswerSender<T> {
    /// Answers with `value`, which goes nowhere once the future waiting for it is gone.
    pub fn send(self, value: T) {
        self.0.settle(Slot::Sent(value));
    }
}

impl<T> Drop for AnswerSender<T> {
    fn drop(&mut self) {
        self.0.settle(Slot::Empty);
    }
}

/// What an [`answer`] resolves to when its [`AnswerSender`] was dropped unsent.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Unanswered;

impl fmt::Display for Unanswered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the sender was dropped without sending an answer")
    }
}

impl std::error::Error for Unanswered {}

pub(super) struct Answered<T>(Arc<Shared<T>>);

impl<T> Future for Answered<T> {
    type Output = Result<T, Unanswered>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut slot = self.0.lock();
        match std::mem::replace(&mut *slot, Slot::Empty) {
            Slot::Sent(value) => Poll::Ready(Ok(value)),
            Slot::Empty => Poll::Ready(Err(Unanswered)),
            Slot::Waiting(_) => {
                *slot = Slot::Waiting(Some(context.waker().clone()));
                Poll::Pending
            }
        }
    }
}

/// A sender and the future of what is sent through it, for an API that answers through a callback: a browser's, a platform's, a client that keeps threads of its own.
///
/// ```ignore
/// let (sender, picked) = answer();
/// chooser.open(move |file| sender.send(file)); // replies whenever it can, on any thread
/// spawn_future(picked, move |file| shown.set(file.ok()));
/// ```
pub fn answer<T: Send + 'static>() -> (
    AnswerSender<T>,
    impl Future<Output = Result<T, Unanswered>> + Send + 'static,
) {
    pair()
}

pub(super) fn pair<T>() -> (AnswerSender<T>, Answered<T>) {
    let shared = Arc::new(Shared(Mutex::new(Slot::Waiting(None))));
    (AnswerSender(Arc::clone(&shared)), Answered(shared))
}
