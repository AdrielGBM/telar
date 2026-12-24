//! Batching and the flush: draining scheduled effects in topological order, once per drain.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::marker::PhantomData;
use std::rc::Rc;

use super::effects::run_effect;
use super::owner::{Disposing, PanicPayload, contain, resume_unless_unwinding};
use super::wakes::{WATCHED_ROUNDS, Wakes};
use super::{EffectId, FlushNotifyHandle, RUNTIME, Runtime, SurfaceHandle};

/// How many times a flush goes round, and a read in the middle of one runs the same memo, before it is taken for a loop.
const MAX_FLUSH_ITERATIONS: usize = 1_000;

pub(crate) fn flush() {
    // A teardown holds its tree half-applied: owners uprooted, effects still registered, signals not yet removed. An effect running now would read state its own disposal has already freed, so `dispose_owner` takes the flush back once the tree is whole again. Nor does a flush nest: the drain already running picks up whatever an effect schedules once that effect returns. A nested drain would clear `flushing` under the outer one, letting settle work run before the outer drain's effects had, and would charge its panics to the effect that happened to open it.
    let entered = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let free = rt.disposing == 0 && !rt.flushing;
        rt.flushing |= free;
        free
    });
    if !entered {
        return;
    }

    // With the runtime shared across surfaces, a panic mid-effect must not leave `flushing` stuck true, which would wedge every surface's scheduling. The guard clears it on any exit; only the flush that raised it gets here, so clearing it restores what it was.
    struct FlushGuard;
    impl Drop for FlushGuard {
        fn drop(&mut self) {
            RUNTIME.with(|rt| {
                let mut rt = rt.borrow_mut();
                rt.flushing = false;
                rt.wakes = None;
                rt.endless = false;
            });
        }
    }

    let (did_work, overflowed, wakes) = {
        let _flush_guard = FlushGuard;
        let mut did_work = false;
        let mut overflowed = true;
        for round in 0..MAX_FLUSH_ITERATIONS {
            // One epoch per drain, not one per flush. The dedup in `run_effect` makes two writes to one signal cost one run, but an effect whose source is written by a later effect in the same cascade must still run again: under a flush-wide epoch that re-run was scheduled, popped and skipped, and nothing rescheduled it. A genuine write-read cycle is still caught by the iteration cap below.
            let endless = RUNTIME.with(|rt| {
                let mut rt = rt.borrow_mut();
                rt.flush_epoch += 1;
                rt.count_towards_endless(round);
                rt.endless
            });
            if endless {
                break;
            }
            if drain_memos() {
                did_work = true;
                continue;
            }
            // Every memo has settled, so the set names user effects alone.
            let pending_batch = RUNTIME.with(|rt| {
                let mut rt = rt.borrow_mut();
                rt.pending_set.clear();
                std::mem::take(&mut rt.pending)
            });
            if pending_batch.is_empty() {
                overflowed = false;
                break;
            }
            did_work = true;
            let mut unrun = Unrun(pending_batch.into_iter());
            for id in unrun.0.by_ref() {
                run_effect(id);
            }
        }
        let wakes = RUNTIME.with(|rt| rt.borrow_mut().wakes.take());
        (did_work, overflowed, wakes)
    };

    if overflowed {
        let wakes = wakes.map(|wakes| wakes.to_string()).unwrap_or_default();
        panic!(
            "reactive flush exceeded {MAX_FLUSH_ITERATIONS} iterations: likely an effect is writing to a signal it depends on, or each of several is writing what wakes the next{wakes}"
        );
    }

    // Notify flush observers (e.g. the runner's redraw waker) after `flushing` is cleared, so a callback that writes a signal can schedule and drive a fresh flush.
    if did_work {
        let cbs: smallvec::SmallVec<[Rc<dyn Fn()>; 2]> = RUNTIME.with(|rt| {
            rt.borrow()
                .flush_callbacks
                .iter()
                .map(|(_, cb)| Rc::clone(cb))
                .collect()
        });
        for cb in cbs {
            cb();
        }
    }
    run_settled();
}

impl Runtime {
    /// Takes note that something in the flush under way is going round for the time after `rounds`: the last ones are watched for the report, and past the limit it is endless.
    pub(super) fn count_towards_endless(&mut self, rounds: usize) {
        if cfg!(debug_assertions) && rounds == MAX_FLUSH_ITERATIONS - WATCHED_ROUNDS {
            self.wakes = Some(Wakes::default());
        }
        self.endless |= rounds >= MAX_FLUSH_ITERATIONS;
    }
}

/// Runs pending memos lowest height first, one at a time, so a memo a recompute schedules still runs before anything higher that reads it; answers whether it ran any.
fn drain_memos() -> bool {
    let mut ran = false;
    while let Some(id) = RUNTIME.with(|rt| next_memo(&mut rt.borrow_mut())) {
        run_effect(id);
        ran = true;
    }
    ran
}

/// The lowest pending memo, or `None` when there is none or it already ran in this drain, where `run_effect` would skip it: a second run gets a drain of its own.
fn next_memo(rt: &mut Runtime) -> Option<EffectId> {
    while let Some(&(Reverse(height), id)) = rt.memo_pending.peek() {
        let due = rt.pending_set.contains(&id)
            && rt
                .effects
                .get(id)
                .is_some_and(|entry| entry.height == height);
        if due && rt.effects[id].last_run_epoch == rt.flush_epoch {
            return None;
        }
        rt.memo_pending.pop();
        if due {
            rt.pending_set.remove(&id);
            return Some(id);
        }
    }
    None
}

/// The rest of a drain, put back on the queue when a panic nothing caught leaves it unrun: those effects are still dirty, and dropping them would leave their readers stale until some unrelated write happened to reschedule them.
struct Unrun(std::vec::IntoIter<EffectId>);

impl Drop for Unrun {
    fn drop(&mut self) {
        let rest: Vec<EffectId> = self.0.by_ref().collect();
        if rest.is_empty() {
            return;
        }
        RUNTIME.with(|rt| {
            let mut rt = rt.borrow_mut();
            for id in rest {
                rt.enqueue(id);
            }
        });
    }
}

/// Defers every effect scheduled inside `f` until it returns, so a run of writes flushes once.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    let open = OpenBatch::open();
    let result = f();
    open.close();
    result
}

/// [`batch`] for running what was kept for later, one after another: `f` is handed where to keep the panics of what it runs, and the first of them, or else one out of the flush, is raised once everything has run and been flushed.
pub(crate) fn batch_contained(f: impl FnOnce(&mut Option<PanicPayload>)) {
    let mut panicked = None;
    let mut flushing = None;
    contain(&mut flushing, || batch(|| f(&mut panicked)));
    resume_unless_unwinding(panicked.or(flushing));
}

/// [`batch`] held by a value instead of a closure, for a batch spanning calls or a `#[track_caller]` body; [`close`](Self::close) ends it and flushes when it was the outermost, while dropping it unclosed, as an unwind does, only ends it, so a panic cannot leave every later flush suppressed.
#[must_use = "dropping an `OpenBatch` ends it without flushing; call `close`"]
pub struct OpenBatch {
    _ui_thread_only: PhantomData<*const ()>,
}

impl OpenBatch {
    /// Begins a batch, deferring effect flushes until it is [`close`](Self::close)d; batches nest.
    pub fn open() -> Self {
        RUNTIME.with(|rt| rt.borrow_mut().batch_depth += 1);
        OpenBatch {
            _ui_thread_only: PhantomData,
        }
    }

    /// Ends the batch and, when it was the outermost, flushes the effects it deferred.
    pub fn close(self) {
        std::mem::forget(self);
        if close_batch() {
            flush_when_settled();
        }
    }
}

impl Drop for OpenBatch {
    fn drop(&mut self) {
        close_batch();
    }
}

/// Ends one level of batching, answering whether [`flush_when_settled`] has anything to do, so a batch that scheduled nothing costs one borrow to close.
fn close_batch() -> bool {
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.batch_depth = rt.batch_depth.saturating_sub(1);
        rt.batch_depth == 0
            && !rt.flushing
            && rt.disposing == 0
            && (!rt.pending.is_empty()
                || !rt.memo_pending.is_empty()
                || !rt.settle_queue.is_empty())
    })
}

/// Flushes what is pending and then runs the settle queue, unless a batch, a flush or a teardown is still open; whichever of those closes last does it instead.
pub(crate) fn flush_when_settled() {
    let due = RUNTIME.with(|rt| {
        let rt = rt.borrow();
        !rt.pending.is_empty() || !rt.memo_pending.is_empty()
    });
    if due && is_settled() {
        flush();
    }
    run_settled();
}

/// Drops every signal, effect and owner, and ends every background task, whose callback would write them, what one of those starts as it is dropped included. A handle from before names nothing after it, and what is dropped may still write through one, which does nothing. A panic out of a value as it drops resumes once all of them are gone. For tests, and for a hot-reload swap.
///
/// # Panics
///
/// When called from inside a running effect, whose frame still depends on the runtime it would drop, or while the runtime is borrowed, as it is while something it holds drops.
pub fn reset_runtime() {
    RUNTIME.with(|cell| {
        let current = cell.ptr.get();
        if !current.is_null() {
            let Ok(rt) = (unsafe { (*current).try_borrow_mut() }) else {
                panic!("reset_runtime called while the runtime is borrowed");
            };
            assert!(
                rt.running_effects == 0,
                "reset_runtime called from inside a running effect"
            );
        }
        crate::task::with_every_task_ended(|| {
            let old_ptr = cell.take_ptr();
            if old_ptr.is_null() {
                return;
            }
            let mut old = unsafe { Box::from_raw(old_ptr) }.into_inner();
            let held = old.empty();
            // Put in place BEFORE what the old one held drops, so whatever that reaches as it goes is this one, where its keys name nothing.
            cell.ptr
                .set(Box::into_raw(Box::new(RefCell::new(Runtime::after(
                    &mut old,
                )))));
            let mut panicked = None;
            {
                let _disposing = Disposing::enter();
                held.drop_each(&mut panicked);
            }
            flush_when_settled();
            resume_unless_unwinding(panicked);
        });
    });
}

/// Installs a callback run after each flush, which is how the runner learns a frame is due.
pub fn set_flush_notify(f: impl Fn() + 'static) -> FlushNotifyHandle {
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let id = rt.next_flush_callback_id;
        rt.next_flush_callback_id += 1;
        rt.flush_callbacks.push((id, Rc::new(f)));
        FlushNotifyHandle {
            id,
            _ui_thread_only: PhantomData,
        }
    })
}

/// Runs `f` once every write made so far has reached its effects — at once if nothing is open, otherwise as the outermost batch, flush or teardown closes — for a decision that must see state an effect derives, not what it was before the write; `f` runs under the surface that was active when it was queued.
pub fn after_settle(f: impl FnOnce() + 'static) {
    if is_settled() {
        f();
        return;
    }
    let surface = super::current_surface();
    RUNTIME.with(|rt| rt.borrow_mut().settle_queue.push((surface, Box::new(f))));
}

fn is_settled() -> bool {
    RUNTIME.with(|rt| {
        let rt = rt.borrow();
        rt.batch_depth == 0 && !rt.flushing && rt.disposing == 0
    })
}

/// Runs what [`after_settle`] queued, if nothing is still holding it back.
pub(crate) fn run_settled() {
    while is_settled() {
        let queued = RUNTIME.with(|rt| std::mem::take(&mut rt.borrow_mut().settle_queue));
        if queued.is_empty() {
            return;
        }
        let mut unrun = UnrunSettled(queued.into_iter());
        for (surface, f) in unrun.0.by_ref() {
            if super::is_surface_disposed(surface) {
                continue;
            }
            super::enter_surface(surface, f);
        }
    }
}

pub(crate) type Settle = (Option<SurfaceHandle>, Box<dyn FnOnce()>);

/// What a panicking settle callback left unrun, put back at the front of the queue so the next settle point runs it, in order. Dropping it would lose work its caller was promised, with nothing to say so.
struct UnrunSettled(std::vec::IntoIter<Settle>);

impl Drop for UnrunSettled {
    fn drop(&mut self) {
        let mut rest: Vec<Settle> = self.0.by_ref().collect();
        if rest.is_empty() {
            return;
        }
        RUNTIME.with(|rt| {
            let mut rt = rt.borrow_mut();
            rest.append(&mut rt.settle_queue);
            rt.settle_queue = rest;
        });
    }
}

#[cfg(test)]
#[path = "settle.test.rs"]
mod settle_tests;
