//! What is asked of a store, done off the UI thread and in the order it was asked.

use std::collections::VecDeque;
use std::panic::Location;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use telar::{answer, detached, spawn_task};

use crate::panel::{self, Asked};
use crate::store::in_force;
use crate::{SecretError, SecretStore};

type Job = Box<dyn FnOnce() + Send>;

/// The work waiting for one store, so a sign-out asked for after a sign-in also comes after it, whichever thread each lands on.
#[derive(Default)]
pub(crate) struct Queue {
    waiting: Mutex<Waiting>,
    at_work: Mutex<()>,
}

#[derive(Default)]
struct Waiting {
    asked: u64,
    jobs: VecDeque<(u64, Job)>,
}

impl Queue {
    fn push(self: &Arc<Self>, job: Job) -> Turn {
        let mut waiting = self.waiting();
        waiting.asked += 1;
        let number = waiting.asked;
        waiting.jobs.push_back((number, job));
        drop(waiting);
        Turn {
            queue: Arc::clone(self),
            number,
        }
    }

    /// The first job waiting, if it was asked for no later than `number`.
    fn next_until(&self, number: u64) -> Option<Job> {
        let mut waiting = self.waiting();
        let is_due = waiting.jobs.front().is_some_and(|(of, _)| *of <= number);
        is_due
            .then(|| waiting.jobs.pop_front())
            .flatten()
            .map(|(_, job)| job)
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The place of one job in its queue. Dropped before it comes, as a canceled task does, it takes the job with it.
struct Turn {
    queue: Arc<Queue>,
    number: u64,
}

impl Turn {
    /// Does every job up to this one that no other turn has done.
    fn take(self) {
        let _at_work = self
            .queue
            .at_work
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while let Some(job) = self.queue.next_until(self.number) {
            job();
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut waiting = self.queue.waiting();
        let at = waiting.jobs.iter().position(|(of, _)| *of == self.number);
        let job = at.and_then(|at| waiting.jobs.remove(at));
        drop(waiting);
        drop(job);
    }
}

/// Has `work` done with the store in force, and answers how it went. The work is under way once this returns and goes on without its future, so what is kept is kept even where nobody waits to hear of it.
#[track_caller]
pub(crate) fn ask<R, W>(
    key: &'static str,
    asked: Asked,
    work: W,
) -> impl Future<Output = Result<R, SecretError>> + Send + use<R, W> + 'static
where
    R: Send + 'static,
    W: FnOnce(&dyn SecretStore) -> Result<R, SecretError> + Send + 'static,
{
    let caller = Location::caller();
    let told = panel::tell(key, asked);
    let opened = in_force();
    let done = Arc::new(Mutex::new(None));
    let result = Arc::clone(&done);
    let store = Arc::clone(&opened.store);
    let turn = opened.queue.push(Box::new(move || {
        let outcome = work(store.as_ref());
        *result.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    }));
    let (sender, answered) = answer();
    detached(|| {
        spawn_task(
            move || {
                turn.take();
                done.lock().unwrap_or_else(PoisonError::into_inner).take()
            },
            move |outcome| {
                let outcome = outcome.unwrap_or_else(|| Err(unanswered()));
                told.ended(outcome.as_ref().err());
                sender.send(outcome);
            },
        )
        .named(asked.task_name())
        .with_origin(caller)
    });
    async move { answered.await.unwrap_or_else(|_| Err(unanswered())) }
}

fn unanswered() -> SecretError {
    SecretError::Failed("the work on it ended without an answer".to_owned())
}

#[cfg(test)]
#[path = "work.test.rs"]
mod tests;
