//! `spawn_task` / `spawn_stream` / `spawn_future` — the supported bridge from background work back into the single-threaded reactive world.
//!
//! Signals are `!Send` by design, so a background result cannot be written where it is produced. The shape that does work is always the same: run the work on a thread, send the **data** back, and let the UI thread write the signal. This module is that shape, once, in the framework: the spawn functions take `Send` work and a `!Send` callback, keep the callback on the calling (UI) thread, and [`drain_tasks`] runs it there once a value arrives — the runner calls that per frame.
//!
//! Work done on a worker comes in two shapes: [`spawn_task`] for work that produces one result, and [`spawn_stream`] for a worker that emits many (a watcher, a scan reporting progress). Work that waits is a future, which [`spawn_future`] polls on this thread, as often as something it waits for wakes it; [`run_on_worker`], [`answer`](answer()) and [`wait`](crate::wait) are what one is written with.
//!
//! A task belongs to the owner in force where it is started, as a signal or an effect created there does: a component's, a row's, or the surface's own outside every scope. Its callback runs under that owner and in the owner's surface, whichever window started it, so it reads the context the component does and may write its signals, and it ends with the owner: the callback is dropped unrun and a stream is told to stop. The work itself is never interrupted. What is under way on a worker runs to its end, so a save whose page was left is still saved. A future is the exception: it is dropped where it stands, and what it was waiting for given up.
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

mod answer;
mod future;
mod pool;
mod registry;
mod worker;

use std::marker::PhantomData;
use std::panic::Location;
use std::sync::{Arc, RwLock};

use rustc_hash::FxHashMap;

use crate::runtime::{
    SurfaceHandle, batch_contained, contain, current_surface, resume_unless_unwinding,
};

pub use answer::{AnswerSender, Unanswered, answer};
pub use future::spawn_future;
use registry::{Callback, Message, WorkerEnd};
pub use registry::{
    TaskEnding, TaskEvent, TaskId, TaskInfo, TaskKind, TaskOrigin, TaskRegistration, accepts_tasks,
    cancel_task, observe_tasks, running_tasks,
};
pub(crate) use registry::{end_owned_by, with_every_task_ended};
pub use worker::{Canceled, WorkerFuture, run_on_worker};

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

/// What a held surface keeps from going on.
enum Held {
    /// Work to run, and the task it was started for, `None` for a step of a future.
    Work(Work, Option<TaskId>),
    /// A future to be polled.
    Woken(TaskId),
}

impl Held {
    /// Whether it is of a task started after `last`.
    fn is_newer_than(&self, last: TaskId) -> bool {
        match self {
            Held::Work(_, task) => task.is_some_and(|task| task > last),
            Held::Woken(task) => *task > last,
        }
    }

    /// Whether it is a poll of a future that ended since.
    fn is_over(&self) -> bool {
        matches!(self, Held::Woken(task) if !registry::is_pending(*task))
    }
}

crate::dropless_thread_local! {
    /// What is kept, in the order it was started or woken, for each surface whose work [`hold_tasks`] holds.
    static HELD: released FxHashMap<SurfaceHandle, Vec<Held>> = FxHashMap::default();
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
    fn named_by(id: TaskId) -> Self {
        Self {
            id,
            _ui_thread_only: PhantomData,
        }
    }

    /// Drops the callback, so anything the worker still posts is discarded, and the future of a [`spawn_future`]. The thread is not interrupted — `std::thread` has no way to do that — but a [`spawn_stream`] worker polling [`Emitter::is_canceled`] can stop on its own. Does nothing to a task that has ended.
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
    let callback = Callback::Once(Box::new(move |value| {
        if let Ok(value) = value.downcast::<T>() {
            on_done(*value);
        }
    }));
    let registered = registry::register(TaskKind::Task, Location::caller(), callback);
    Task::named_by(started(registered, |end| {
        Box::new(move || {
            let value = work();
            if !end.is_canceled() {
                end.post(Message::Item(Box::new(value)));
            }
        })
    }))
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
    Task::named_by(started(registered, |end| {
        let emitter = Emitter::<T> {
            end: Arc::new(end),
            _item: PhantomData,
        };
        Box::new(move || work(emitter))
    }))
}

/// Runs the callback of every value posted since the last call whose task has not ended, and polls every future woken since. The runner calls this once per frame, on the UI thread, before `App::on_frame`.
///
/// Callbacks run inside a batch, so a frame's worth of deliveries costs one flush. A panic out of one goes to the nearest [`PanicCatch`](crate::PanicCatch) above its owner, as an effect's does, and stops none of the others: the first nobody answers for is raised once they have run.
pub fn drain_tasks() {
    registry::drain();
}

/// Keeps the work of every [`spawn_task`], [`spawn_stream`] and [`run_on_worker`] started while `surface` is the active one on this thread, rather than handing it to a worker, and the polls of every [`spawn_future`] started then, until [`run_held_tasks`] runs them, in the order they were started. For a scripted drive of one surface, as a preview's play drives its canvas: the work runs and comes back where the script says, the same on every target, while every other surface's goes on as before. [`release_tasks`] ends it.
pub fn hold_tasks(surface: SurfaceHandle) {
    HELD.with(|held| {
        held.borrow_mut().entry(surface).or_default();
    });
}

/// Runs here what [`hold_tasks`] kept for `surface`, in order: the work, posting what it hands back for the next [`drain_tasks`], and the polls of the futures woken, each future taken through its steps until it waits for something that is not work. Tasks started meanwhile are kept for the next call. Answers whether there was anything to run. A future whose steps never end never lets this return. What panics ends its own task alone: the first panic is raised once the rest has run.
pub fn run_held_tasks(surface: SurfaceHandle) -> bool {
    if !holds(surface) {
        return false;
    }
    let mut ran = false;
    let mut out_running = Vec::new();
    let last = registry::last_started();
    let mut panicked = None;
    loop {
        let held = take_held(surface, last);
        if held.is_empty() {
            break;
        }
        ran = true;
        contain(&mut panicked, || {
            batch_contained(|panicked| {
                for held in held {
                    match held {
                        Held::Work(job, _) => contain(panicked, job),
                        Held::Woken(id) => {
                            if !registry::poll(id, panicked) {
                                out_running.push(id);
                            }
                        }
                    }
                }
            });
        });
    }
    for id in out_running {
        registry::ask_again(id);
    }
    resume_unless_unwinding(panicked);
    ran
}

/// Takes what is kept for `surface` of the tasks started up to `last`, leaving the others.
fn take_held(surface: SurfaceHandle, last: TaskId) -> Vec<Held> {
    let woken = registry::take_woken(surface);
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        let Some(kept) = held.get_mut(&surface) else {
            return Vec::new();
        };
        kept.extend(woken.into_iter().map(Held::Woken));
        let (later, now) = std::mem::take(kept)
            .into_iter()
            .filter(|held| !held.is_over())
            .partition(|held| held.is_newer_than(last));
        *kept = later;
        now
    })
}

/// Ends [`hold_tasks`] for `surface`: the work still kept for it goes to the workers and its futures are polled by the next [`drain_tasks`], as everything it starts from now on is.
pub fn release_tasks(surface: SurfaceHandle) {
    let kept = HELD.with(|held| held.borrow_mut().remove(&surface));
    for held in kept.into_iter().flatten() {
        match held {
            Held::Work(job, _) => pool::submit(job),
            Held::Woken(id) => registry::ask_again(id),
        }
    }
}

/// Dispatches the work of a task just registered, unless it was refused, and answers its id.
fn started(registered: Result<WorkerEnd, TaskId>, work: impl FnOnce(WorkerEnd) -> Work) -> TaskId {
    match registered {
        Ok(end) => {
            let id = end.id();
            dispatch(work(end), Some(id));
            id
        }
        Err(refused) => refused,
    }
}

/// Hands `job`, started for `task`, to a worker, or keeps it while the active surface's work is held.
fn dispatch(job: Work, task: Option<TaskId>) {
    match current_surface().filter(|surface| holds(*surface)) {
        Some(surface) => keep(surface, Held::Work(job, task)),
        None => pool::submit(job),
    }
}

/// Keeps the future of `id` from being polled while the work of `surface` is held. Answers whether it is.
fn keep_woken(surface: SurfaceHandle, id: TaskId) -> bool {
    let held = holds(surface);
    if held {
        keep(surface, Held::Woken(id));
    }
    held
}

fn holds(surface: SurfaceHandle) -> bool {
    HELD.with(|held| held.borrow().contains_key(&surface))
}

fn keep(surface: SurfaceHandle, what: Held) {
    HELD.with(|held| held.borrow_mut().entry(surface).or_default().push(what));
}

/// Ends every task, then stops the worker pool, for a test that starts from none. A library about to be unmapped needs no call: its pool is joined and its callbacks go as its thread is [released](crate::thread_exit::release_guest), so a reload waits for background work under way too.
pub fn reset_tasks() {
    // Ended first, which is what tells work still under way to stop: joining it before would wait it out.
    with_every_task_ended(|| {
        pool::shutdown_and_join();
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
