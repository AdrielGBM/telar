//! `spawn_task` / `spawn_answer` / `spawn_stream` — the supported bridge from a worker thread back into the single-threaded reactive world.
//!
//! Signals are `!Send` by design, so a background result cannot be written where it is produced. The shape that does work is always the same: run the work on a thread, send the **data** back, and let the UI thread write the signal. This module is that shape, once, in the framework: the spawn functions take `Send` work and a `!Send` callback, keep the callback on the calling (UI) thread, and [`drain_tasks`] runs it there once a value arrives — the runner calls that per frame.
//!
//! Two shapes, because background work comes in two: [`spawn_task`] for work that produces one result, and [`spawn_stream`] for a worker that emits many (a watcher, a scan reporting progress). The one-result shape has a second spelling, [`spawn_answer`], for work that replies after it returns, through a callback; [`spawn_task`] is built on it.
//!
//! A task belongs to the owner in force where it is started, as a signal or an effect created there does: a component's, a row's, or the surface's own outside every scope. Its callback runs under that owner and in the owner's surface, whichever window started it, so it reads the context the component does and may write its signals, and it ends with the owner: the callback is dropped unrun and a stream is told to stop. The work itself is never interrupted. What is under way on a worker runs to its end, so a save whose page was left is still saved.
//!
//! Work that has to deliver after the component starting it is gone says to whom it belongs instead:
//!
//! ```ignore
//! let page = current_owner();                            // in the component it belongs to
//! with_owner(page, || spawn_task(work, on_done));        // from a row of it, a menu, a dialog
//!
//! detached(|| spawn_task(work, on_done));                // to nobody: until it is done
//! ```
//!
//! A script driving one surface, as a preview's play drives its canvas, [holds](hold_tasks) that surface's work instead: it waits on the UI thread until the script [runs it](run_held_tasks), so it comes back at the same step on every target, threads or none.

mod pool;
mod registry;

use std::marker::PhantomData;
use std::panic::Location;
use std::sync::{Arc, RwLock};

use rustc_hash::FxHashMap;

use crate::runtime::{SurfaceHandle, contain, current_surface, resume_unless_unwinding};

use registry::{Callback, Message, WorkerEnd};
pub use registry::{
    TaskEnding, TaskEvent, TaskId, TaskInfo, TaskKind, TaskOrigin, TaskRegistration, accepts_tasks,
    cancel_task, observe_tasks, running_tasks,
};
pub(crate) use registry::{end_owned_by, with_every_task_ended};

type Waker = Arc<dyn Fn() + Send + Sync>;

/// Set by the runner so a finishing worker, or a timer due sooner than the loop meant to sleep, can wake the UI loop. Absent in headless and test contexts, where the caller drives [`drain_tasks`] itself.
static TASK_WAKER: RwLock<Option<Waker>> = RwLock::new(None);

/// Installs the process-global "wake the UI loop" used after a task posts a value, and when a [`run_after`](crate::run_after) is scheduled to come due before anything the loop was waiting for. The runner passes the same wake an app gets from `AppContext::redraw_waker`.
pub fn set_task_waker(wake: impl Fn() + Send + Sync + 'static) {
    let previous = TASK_WAKER
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .replace(Arc::new(wake));
    if previous.is_none() {
        crate::thread_exit::on_unload(release_task_waker);
    }
}

fn release_task_waker() {
    let waker = TASK_WAKER.write().unwrap_or_else(|e| e.into_inner()).take();
    drop(waker);
}

pub(crate) fn wake_loop() {
    let waker = TASK_WAKER.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(wake) = waker {
        wake();
    }
}

/// Background work, as a worker runs it or a held surface keeps it.
type Work = Box<dyn FnOnce() + Send>;

crate::dropless_thread_local! {
    /// The work kept, in the order it was started, for each surface whose work [`hold_tasks`] holds.
    static HELD: released FxHashMap<SurfaceHandle, Vec<Work>> = FxHashMap::default();
}

/// A spawned task or stream, named by a `Copy` handle that a signal can hold and any number of closures capture. Letting go of it ends nothing: the task stays with the owner it was started under, which ends it when it goes (see [`spawn_task`]). Keep it to [`cancel`](Task::cancel) the task sooner, or to ask whether it [is pending](Task::is_pending).
///
/// Starting work, who owns it and how to have it outlive that are told with examples in [docs/background-work.md](https://github.com/AdrielGBM/telar/blob/main/docs/background-work.md).
///
/// Deliberately `!Send`: the callback it controls lives in the spawning thread's registry, so a handle taken to another thread could only cancel that thread's tasks instead.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Task {
    id: TaskId,
    _ui_thread_only: PhantomData<*const ()>,
}

impl Task {
    /// Drops the callback, so anything the worker still posts is discarded. The thread is not interrupted — `std::thread` has no way to do that — but a [`spawn_stream`] worker polling [`Emitter::is_canceled`] can stop on its own. Does nothing to a task that has ended.
    pub fn cancel(self) {
        cancel_task(self.id);
    }

    /// Whether the callback is still registered — the value has yet to arrive, or the stream is still open.
    pub fn is_pending(&self) -> bool {
        registry::is_pending(self.id)
    }

    /// What [`running_tasks`], [`cancel_task`] and a [`TaskEvent`] call it.
    pub fn id(&self) -> TaskId {
        self.id
    }

    /// Names it for whoever looks at what is running, where the line that started it is not enough: one that starts several, or one in generated code.
    pub fn named(self, name: &'static str) -> Self {
        registry::describe(self.id, |origin| origin.name = Some(name));
        self
    }

    /// Says that `at` started it, for code that starts work on behalf of a caller it no longer has: a loader made in one place and asked from another.
    pub fn with_origin(self, at: &'static Location<'static>) -> Self {
        registry::describe(self.id, |origin| origin.at = at);
        self
    }
}

/// Runs `work` on a background thread and `on_done` with its result **on this thread**, during a later frame's [`drain_tasks`].
///
/// This is the only sanctioned way to move a result from another thread into a signal: `on_done` stays here, so it may close over `!Send` state such as signal handles and write them directly, while `work` and the value it produces cross the thread boundary and must be `Send`.
///
/// ```ignore
/// spawn_task(
///     || expensive_query(),          // worker thread
///     move |rows| results.set(rows), // UI thread, a later frame
/// );
/// ```
///
/// Work runs on a pooled thread that may block freely — the pool grows rather than starve. A panic inside `work` abandons the task: `on_done` is dropped without running.
///
/// The task belongs to the owner in force here, a component or a row of one, and ends with it: `on_done` then never runs, while `work` still runs to its end. To have it outlive what starts it, start it under the owner it does belong to, `with_owner(page, || spawn_task(…))` with `page` that component's [`current_owner`](crate::current_owner), or under none, `detached(|| spawn_task(…))`. [docs/background-work.md](https://github.com/AdrielGBM/telar/blob/main/docs/background-work.md#outliving-what-started-it) tells which to pick.
#[track_caller]
pub fn spawn_task<T, W, F>(work: W, on_done: F) -> Task
where
    T: Send + 'static,
    W: FnOnce() -> T + Send + 'static,
    F: FnOnce(T) + 'static,
{
    let work = move |answer: Answer<T>| answer.send(work());
    start_answer(TaskKind::Task, Location::caller(), work, on_done)
}

/// The worker's end of a [`spawn_answer`], for sending its one value back to the UI thread. `Send`, so the work can hand it to a callback that fires later, on any thread.
///
/// Dropping it unsent abandons the task, as a panic in [`spawn_task`]'s work does: the callback is dropped without running.
pub struct Answer<T> {
    end: WorkerEnd,
    _value: PhantomData<fn(T)>,
}

impl<T: Send + 'static> Answer<T> {
    /// Sends the task's value and wakes the UI loop; the callback runs with it during a later [`drain_tasks`]. Discarded once the task is canceled.
    pub fn send(self, value: T) {
        if !self.end.is_canceled() {
            self.end.post(Message::Item(Box::new(value)));
        }
    }
}

/// Runs `work` on a background thread, handing it an [`Answer`], and `on_done` **on this thread** with the value sent through it, during a later frame's [`drain_tasks`].
///
/// The [`spawn_task`] shape for work whose result arrives after it returns: the task completes when the answer is sent, not when `work` returns, so `work` may pass the answer to a callback-driven API that replies later, from another thread or, on the web, a later turn of the event loop.
///
/// ```ignore
/// spawn_answer(
///     |answer| backend.fetch(move |bytes| answer.send(bytes)), // replies whenever it can
///     move |bytes| contents.set(bytes),                        // UI thread, a later frame
/// );
/// ```
///
/// An answer dropped unsent, by `work` or by a panic in it, abandons the task: `on_done` is dropped without running.
#[track_caller]
pub fn spawn_answer<T, W, F>(work: W, on_done: F) -> Task
where
    T: Send + 'static,
    W: FnOnce(Answer<T>) + Send + 'static,
    F: FnOnce(T) + 'static,
{
    start_answer(TaskKind::Answer, Location::caller(), work, on_done)
}

fn start_answer<T, W, F>(
    kind: TaskKind,
    at: &'static Location<'static>,
    work: W,
    on_done: F,
) -> Task
where
    T: Send + 'static,
    W: FnOnce(Answer<T>) + Send + 'static,
    F: FnOnce(T) + 'static,
{
    let callback = Callback::Once(Box::new(move |value| {
        if let Ok(value) = value.downcast::<T>() {
            on_done(*value);
        }
    }));
    let id = started(registry::register(kind, at, callback), |end| {
        let answer = Answer::<T> {
            end,
            _value: PhantomData,
        };
        Box::new(move || work(answer))
    });
    Task {
        id,
        _ui_thread_only: PhantomData,
    }
}

/// The worker's handle to a [`spawn_stream`], for posting items back to the UI thread. `Send` and cloneable, so the work can hand it to nested helpers or a callback-driven library.
pub struct Emitter<T> {
    end: Arc<WorkerEnd>,
    _item: PhantomData<fn(T)>,
}

impl<T: Send + 'static> Emitter<T> {
    /// Posts one item and wakes the UI loop. A no-op once the stream is canceled.
    pub fn emit(&self, item: T) {
        if self.is_canceled() {
            return;
        }
        self.end.post(Message::Item(Box::new(item)));
    }

    /// Whether the stream has ended, by its [`Task`] or with its owner. A long-running worker should poll this and return — nothing else can stop it, and everything it emits from here on is discarded.
    pub fn is_canceled(&self) -> bool {
        self.end.is_canceled()
    }
}

impl<T> Clone for Emitter<T> {
    fn clone(&self) -> Self {
        Self {
            end: Arc::clone(&self.end),
            _item: PhantomData,
        }
    }
}

/// Runs `work` on a background thread, handing it an [`Emitter`], and runs `on_item` **on this thread** for every item it emits — in order, during the frames that follow. `on_end` runs once the worker returns.
///
/// The [`spawn_task`] shape for work that produces many values rather than one: a file watcher, a scan reporting progress, a paged download.
///
/// ```ignore
/// spawn_stream(
///     |out| for path in walk_project() { out.emit(path); },
///     move |path| found.update(|list| list.push(path)),
///     move || scanning.set(false),
/// );
/// ```
///
/// `on_end` fires after the last item, whether the worker returned or unwound — a stream cannot report *why* it stopped, only that it did. Canceling instead drops both callbacks, so `on_end` does **not** run: the caller already knows, and is usually the one tearing that state down.
///
/// Everything posted between two frames is run in the next one, so a worker that emits faster than the UI can absorb makes for long frames. Emit coarse progress, not one item per unit of work.
#[track_caller]
pub fn spawn_stream<T, W, F, E>(work: W, mut on_item: F, on_end: E) -> Task
where
    T: Send + 'static,
    W: FnOnce(Emitter<T>) + Send + 'static,
    F: FnMut(T) + 'static,
    E: FnOnce() + 'static,
{
    let callback = Callback::Stream {
        item: Box::new(move |value| {
            if let Ok(value) = value.downcast::<T>() {
                on_item(*value);
            }
        }),
        end: Box::new(on_end),
    };
    let registered = registry::register(TaskKind::Stream, Location::caller(), callback);
    let id = started(registered, |end| {
        let emitter = Emitter::<T> {
            end: Arc::new(end),
            _item: PhantomData,
        };
        Box::new(move || work(emitter))
    });
    Task {
        id,
        _ui_thread_only: PhantomData,
    }
}

/// Runs the callback of every value posted since the last call whose task has not ended. The runner calls this once per frame, on the UI thread, before `App::on_frame`.
///
/// Callbacks run inside a batch, so a frame's worth of deliveries costs one flush. A panic out of one goes to the nearest [`PanicCatch`](crate::PanicCatch) above its owner, as an effect's does, and stops none of the others: the first nobody answers for is raised once they have run.
pub fn drain_tasks() {
    registry::drain();
}

/// Keeps the work of every [`spawn_task`], [`spawn_answer`] and [`spawn_stream`] started while `surface` is the active one on this thread, rather than handing it to a worker, until [`run_held_tasks`] runs it, in the order it was started. For a scripted drive of one surface, as a preview's play drives its canvas: the work runs and comes back where the script says, the same on every target, while every other surface's goes on as before. [`release_tasks`] ends it.
pub fn hold_tasks(surface: SurfaceHandle) {
    HELD.with(|held| {
        held.borrow_mut().entry(surface).or_default();
    });
}

/// Runs, here and in the order it was started, the work [`hold_tasks`] kept for `surface`, posting what it hands back for the next [`drain_tasks`]. Answers whether there was any. Work that panics abandons its own task alone, as it does on a worker: the first panic is raised here once the rest has run.
pub fn run_held_tasks(surface: SurfaceHandle) -> bool {
    let work = HELD.with(|held| {
        held.borrow_mut()
            .get_mut(&surface)
            .map(std::mem::take)
            .unwrap_or_default()
    });
    let ran = !work.is_empty();
    let mut panicked = None;
    for job in work {
        contain(&mut panicked, job);
    }
    resume_unless_unwinding(panicked);
    ran
}

/// Ends [`hold_tasks`] for `surface`: the work still kept for it goes to the workers, as everything it starts from now on does.
pub fn release_tasks(surface: SurfaceHandle) {
    let kept = HELD.with(|held| held.borrow_mut().remove(&surface));
    for job in kept.into_iter().flatten() {
        pool::submit(job);
    }
}

/// Dispatches the work of a task just registered, unless it was refused, and answers its id.
fn started(registered: Result<WorkerEnd, TaskId>, work: impl FnOnce(WorkerEnd) -> Work) -> TaskId {
    match registered {
        Ok(end) => {
            let id = end.id();
            dispatch(work(end));
            id
        }
        Err(refused) => refused,
    }
}

/// Hands `job` to a worker, or keeps it while the active surface's work is held.
fn dispatch(job: Work) {
    let unheld = HELD.with(|held| {
        let mut held = held.borrow_mut();
        match current_surface().and_then(|surface| held.get_mut(&surface)) {
            Some(kept) => {
                kept.push(job);
                None
            }
            None => Some(job),
        }
    });
    if let Some(job) = unheld {
        pool::submit(job);
    }
}

/// Stops the worker pool and drops every pending callback. Called before a hot-reload dylib is closed: its threads are parked in, and its callbacks are made of, code that is about to be unmapped.
///
/// Joining the pool means a reload waits for in-flight background work — see `pool::shutdown_and_join`.
pub fn reset_tasks() {
    registry::signal_workers();
    // Before the registry is emptied, so a worker still finishing has a live mailbox to post its `End` into.
    pool::shutdown_and_join();
    with_every_task_ended(|| {
        registry::forget();
        let held = HELD.with(|held| std::mem::take(&mut *held.borrow_mut()));
        drop(held);
    });
}

#[cfg(test)]
#[path = "task.test.rs"]
mod tests;

#[cfg(test)]
#[path = "task.owner.test.rs"]
mod owner_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "owned.model.test.rs"]
mod model_tests;
