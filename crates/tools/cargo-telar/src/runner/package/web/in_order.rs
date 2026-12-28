//! Work done on several threads at once whose results come back in the order it was asked for.

use std::num::NonZeroUsize;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What `work` makes of each of `items`, in their order, on at most `threads` threads at once.
///
/// The error returned is the first in that order, whichever came first in time: once one is known nothing more is started, and what was started ends first.
pub(super) fn in_order<T: Sync, R: Send + Sync, E: Send + Sync>(
    items: &[T],
    threads: NonZeroUsize,
    work: impl Fn(&T) -> Result<R, E> + Sync,
) -> Result<Vec<R>, E> {
    let next = AtomicUsize::new(0);
    let done: Vec<OnceLock<Result<R, E>>> = items.iter().map(|_| OnceLock::new()).collect();
    let take_turns = || {
        while let Some(at) =
            Some(next.fetch_add(1, Ordering::Relaxed)).filter(|at| *at < items.len())
        {
            if done[at].get_or_init(|| work(&items[at])).is_err() {
                next.store(items.len(), Ordering::Relaxed);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads.get().min(items.len()) {
            scope.spawn(take_turns);
        }
    });
    done.into_iter().map_while(OnceLock::into_inner).collect()
}

#[cfg(test)]
#[path = "in_order.test.rs"]
mod tests;
