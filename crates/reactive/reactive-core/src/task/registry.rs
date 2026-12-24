//! What is running: an entry for every task and stream from the call that starts it to its ending, holding its callback meanwhile, and what is told as each starts and ends.

use std::any::Any;
use std::cell::Cell;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::panic::Location;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use web_time::Instant;

use crate::home::Home;
use crate::runtime::{
    OwnerId, OwnerKey, PanicPayload, SurfaceHandle, answered_above, batch_contained, contain,
    enter_surface, owner_is_alive, resume_unless_unwinding, untracked,
};
use crate::thread_clock_now;

/// Names a task or a stream among those its thread started; no other ever takes the same one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TaskId(u64);

/// Which of the three ways a task was started, and so how many values it may deliver.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskKind {
    /// [`spawn_task`](crate::spawn_task): the one value its work returns.
    Task,
    /// [`spawn_answer`](crate::spawn_answer): the one value its work answers with, whenever it does.
    Answer,
    /// [`spawn_stream`](crate::spawn_stream): every value its work emits.
    Stream,
}

/// What started a task: the line that did, and the name [`Task::named`](crate::Task::named) gave it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TaskOrigin {
    /// The call that started it.
    pub at: &'static Location<'static>,
    /// What it was named, where one line starts several.
    pub name: Option<&'static str>,
}

/// One task as [`running_tasks`] and a [`TaskEvent`] tell of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TaskInfo {
    /// What [`cancel_task`] takes.
    pub id: TaskId,
    /// How it was started.
    pub kind: TaskKind,
    /// What started it.
    pub origin: TaskOrigin,
    /// What it ends with, `None` for one started [detached](crate::detached).
    pub owner: Option<OwnerId>,
    /// The surface it delivers in, its owner's own or, for one started detached, the one it was started in; `None` for the ambient world.
    pub surface: Option<SurfaceHandle>,
    /// When it started, on the [thread's clock](crate::thread_clock_now).
    pub started: Instant,
    /// How many values its callback has been handed.
    pub delivered: u64,
}

/// How a task ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskEnding {
    /// It handed over its value, or its stream ran to its end. An error the work returns is a value like any other.
    Delivered,
    /// [`Task::cancel`](crate::Task::cancel) or [`cancel_task`] ended it.
    Canceled,
    /// The owner it belonged to went before it was done: its component, its surface or the whole runtime.
    OwnerGone,
    /// Its work let go of the answer without sending one.
    Unanswered,
    /// Its work panicked.
    WorkPanicked,
    /// Its callback panicked.
    CallbackPanicked,
}

/// What [`observe_tasks`] is told.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TaskEvent {
    /// A task started. Its origin is the call itself: a [name](TaskOrigin::name), or [another origin](crate::Task::with_origin), is given to the handle that call returns.
    Started(TaskInfo),
    /// A task ended: nothing more of it is delivered.
    Ended(TaskInfo, TaskEnding),
    /// The work of a task, which no ending interrupts, is done as well.
    WorkerDone(TaskId),
}

pub(super) enum Message {
    Item(Box<dyn Any + Send>),
    /// The worker let go of its end, by returning or by unwinding.
    End {
        panicked: bool,
    },
}

/// Values waiting for the UI thread to pick them up. Shared with every worker this thread spawned, so a worker that outlives the UI thread's interest still has somewhere valid to post into.
#[derive(Default)]
struct Mailbox {
    // Workers only push and the drain only takes, so a poisoned lock carries no torn state and recovering keeps one panicking task from wedging every future one. Push order is delivery order.
    posted: Mutex<Vec<(TaskId, Message)>>,
}

impl Mailbox {
    fn post(&self, id: TaskId, message: Message) {
        self.posted
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, message));
    }

    fn take(&self) -> Vec<(TaskId, Message)> {
        std::mem::take(&mut *self.posted.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Puts `messages` back ahead of what was posted since they were taken, so each task still hears its own in order.
    fn put_back(&self, messages: Vec<(TaskId, Message)>) {
        let mut posted = self.posted.lock().unwrap_or_else(|e| e.into_inner());
        let since = std::mem::replace(&mut *posted, messages);
        posted.extend(since);
    }
}

/// What the UI thread runs for a delivered value. The distinction is lifetime: a task's callback is consumed by its one value, a stream's outlives every item and is followed by a close.
pub(super) enum Callback {
    Once(Box<dyn FnOnce(Box<dyn Any + Send>)>),
    Stream {
        item: Box<dyn FnMut(Box<dyn Any + Send>)>,
        end: Box<dyn FnOnce()>,
    },
}

struct PendingTask {
    /// `None` while it runs, when it may start and end tasks, its own included.
    callback: Option<Callback>,
    home: Home,
    canceled: Arc<AtomicBool>,
    kind: TaskKind,
    origin: TaskOrigin,
    started: Instant,
    delivered: u64,
}

impl PendingTask {
    fn info(&self, id: TaskId) -> TaskInfo {
        TaskInfo {
            id,
            kind: self.kind,
            origin: self.origin,
            owner: self.home.owner,
            surface: self.home.surface,
            started: self.started,
            delivered: self.delivered,
        }
    }
}

#[derive(Clone)]
struct Observer {
    id: u64,
    home: Home,
    on: Rc<dyn Fn(&TaskEvent)>,
}

#[derive(Default)]
struct TaskRegistry {
    next_id: u64,
    pending: FxHashMap<TaskId, PendingTask>,
    /// The tasks each owner holds, so tearing down a tree that runs nothing asks nothing of `pending`.
    owned: FxHashMap<OwnerId, SmallVec<[TaskId; 1]>>,
    mailbox: Arc<Mailbox>,
    /// What the drain under way has yet to hand over, here rather than on its stack so one a callback starts goes on from there instead of overtaking it.
    arrived: VecDeque<(TaskId, Message)>,
    observers: Vec<Observer>,
    next_observer: u64,
}

impl TaskRegistry {
    fn insert(&mut self, id: TaskId, task: PendingTask) {
        if let Some(owner) = task.home.owner {
            self.owned.entry(owner).or_default().push(id);
        }
        self.pending.insert(id, task);
    }

    fn remove(&mut self, id: TaskId) -> Option<PendingTask> {
        let task = self.pending.remove(&id)?;
        if let Some(owner) = task.home.owner
            && let Some(held) = self.owned.get_mut(&owner)
        {
            held.retain(|held| *held != id);
            if held.is_empty() {
                self.owned.remove(&owner);
            }
        }
        Some(task)
    }
}

impl Drop for TaskRegistry {
    fn drop(&mut self) {
        let _refusing = Refusing::enter();
        self.pending.clear();
    }
}

crate::dropless_thread_local! {
    static TASKS: released TaskRegistry = TaskRegistry::default();
    static REFUSING: Cell<bool> = const { Cell::new(false) };
}

/// Refuses every task started until it drops, while all there are end.
struct Refusing(bool);

impl Refusing {
    fn enter() -> Self {
        Self(REFUSING.with(|refusing| refusing.replace(true)))
    }
}

impl Drop for Refusing {
    fn drop(&mut self) {
        REFUSING.with(|refusing| refusing.set(self.0));
    }
}

/// Whether a task started now runs: not while [`reset_runtime`](crate::reset_runtime), [`reset_tasks`](crate::reset_tasks) or the release of this thread ends every one there is, when [`spawn_task`](crate::spawn_task) and the others drop the work and the callback unrun. For whoever starts the next piece of work as one ends, which must not then.
pub fn accepts_tasks() -> bool {
    !REFUSING.with(Cell::get)
}

/// The worker's end of a task. Posting `End` from `Drop` is what releases the callback on *both* exits — a normal return and an unwind — so work that panics abandons its task instead of leaving it pending forever.
pub(super) struct WorkerEnd {
    mailbox: Arc<Mailbox>,
    id: TaskId,
    canceled: Arc<AtomicBool>,
}

impl WorkerEnd {
    pub(super) fn id(&self) -> TaskId {
        self.id
    }

    pub(super) fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::Relaxed)
    }

    pub(super) fn post(&self, message: Message) {
        self.mailbox.post(self.id, message);
        super::wake_loop();
    }
}

impl Drop for WorkerEnd {
    fn drop(&mut self) {
        self.post(Message::End {
            panicked: std::thread::panicking(),
        });
    }
}

/// Enters a task started now and answers its worker's end, or only its id when it [is refused](accepts_tasks): there is then no work to dispatch, and nobody is told of it, or whoever starts another as each ends would never let the ending finish.
pub(super) fn register(
    kind: TaskKind,
    at: &'static Location<'static>,
    callback: Callback,
) -> Result<WorkerEnd, TaskId> {
    let id = TASKS.with(|t| {
        let mut registry = t.borrow_mut();
        registry.next_id += 1;
        TaskId(registry.next_id)
    });
    if !accepts_tasks() {
        return Err(id);
    }
    let task = PendingTask {
        callback: Some(callback),
        home: Home::here(),
        canceled: Arc::new(AtomicBool::new(false)),
        kind,
        origin: TaskOrigin { at, name: None },
        started: thread_clock_now(),
        delivered: 0,
    };
    let (end, info) = TASKS.with(|t| {
        let mut registry = t.borrow_mut();
        let end = WorkerEnd {
            id,
            mailbox: Arc::clone(&registry.mailbox),
            canceled: Arc::clone(&task.canceled),
        };
        let info = task.info(id);
        registry.insert(id, task);
        (end, info)
    });
    report(TaskEvent::Started(info));
    Ok(end)
}

/// Changes what the task `id` says started it, if it is still running.
pub(super) fn describe(id: TaskId, change: impl FnOnce(&mut TaskOrigin)) {
    TASKS.with(|t| {
        if let Some(task) = t.borrow_mut().pending.get_mut(&id) {
            change(&mut task.origin);
        }
    });
}

pub(super) fn is_pending(id: TaskId) -> bool {
    TASKS.with(|t| t.borrow().pending.contains_key(&id))
}

/// Ends the task `id`, answering whether it was still running.
pub(super) fn end(id: TaskId, how: TaskEnding) -> bool {
    let mut panicked = None;
    let ended = end_contained(id, how, &mut panicked);
    resume_unless_unwinding(panicked);
    ended
}

/// [`end`] keeping in `panicked` the first panic out of what the task held or of whoever observes.
fn end_contained(id: TaskId, how: TaskEnding, panicked: &mut Option<PanicPayload>) -> bool {
    let Some(ended) = finish(id, how, None, panicked) else {
        return false;
    };
    contain(panicked, || report(ended));
    true
}

/// What a callback runs as its task ends.
type Last = Box<dyn FnOnce()>;

/// The one way a task ends, whatever ends it: it leaves the registry, its worker is told, `last` runs and what the task still held is dropped where it delivers, its first panic kept in `panicked`. Answers what to tell whoever observes, or `None` when it had ended already.
fn finish(
    id: TaskId,
    how: TaskEnding,
    last: Option<Last>,
    panicked: &mut Option<PanicPayload>,
) -> Option<TaskEvent> {
    // Outside the borrow from here on: what a callback captured may start or end tasks as it is dropped.
    let task = TASKS.with(|t| t.borrow_mut().remove(id))?;
    task.canceled.store(true, Ordering::Relaxed);
    let info = task.info(id);
    let completed = last.is_none_or(|last| completes(task.home, last, panicked));
    let_go(task.home, task.callback, panicked);
    let how = match completed {
        true => how,
        false => TaskEnding::CallbackPanicked,
    };
    Some(TaskEvent::Ended(info, how))
}

/// Drops `callback` in the surface it delivers in, even one coming down, whose worlds what it captured may still withdraw from.
fn let_go(home: Home, callback: Option<Callback>, panicked: &mut Option<PanicPayload>) {
    contain(panicked, || enter_surface(home.surface, || drop(callback)));
}

/// Runs `f` in `home`, keeping the panic that comes out of it, and answers whether none did.
fn completes(home: Home, f: impl FnOnce(), panicked: &mut Option<PanicPayload>) -> bool {
    let mut raised = None;
    contain(&mut raised, || home.run(f));
    let completed = raised.is_none();
    if let Some(payload) = raised {
        panicked.get_or_insert(payload);
    }
    completed
}

/// Hands every value posted since the last call to the task it is for, all inside one batch.
pub(super) fn drain() {
    let is_idle = TASKS.with(|t| {
        let mut registry = t.borrow_mut();
        let posted = registry.mailbox.take();
        registry.arrived.extend(posted);
        registry.arrived.is_empty()
    });
    if is_idle {
        return;
    }
    batch_contained(|panicked| {
        let mut early = Vec::new();
        while let Some((id, message)) = TASKS.with(|t| t.borrow_mut().arrived.pop_front()) {
            if let Some(message) = deliver(id, message, panicked) {
                early.push((id, message));
            }
        }
        if !early.is_empty() {
            TASKS.with(|t| t.borrow().mailbox.put_back(early));
            super::wake_loop();
        }
    });
}

/// Hands `message` to the task `id`, or back to the caller while that task's callback is running further up the stack, which drained from inside it: a stream cannot be re-entered.
fn deliver(id: TaskId, message: Message, panicked: &mut Option<PanicPayload>) -> Option<Message> {
    let worker_is_done = matches!(message, Message::End { .. });
    let found = TASKS.with(|t| {
        let mut registry = t.borrow_mut();
        let task = registry.pending.get_mut(&id)?;
        Some((task.home, task.callback.take()))
    });
    match found {
        // Ended already, so whatever its worker posts since is discarded.
        None => {}
        Some((_, None)) => return Some(message),
        // Drained by something its owner's teardown runs before it comes to the tasks.
        Some((home, Some(callback))) if home.owner.is_some_and(|owner| !owner_is_alive(owner)) => {
            give_back(id, callback);
            end_contained(id, TaskEnding::OwnerGone, panicked);
        }
        Some((home, Some(callback))) => {
            let mut unreported = None;
            answered_above(home.owner, panicked, |raised| {
                if let Some(ended) = run(id, home, callback, message, raised) {
                    contain(&mut unreported, || report(ended));
                }
            });
            if let Some(payload) = unreported {
                panicked.get_or_insert(payload);
            }
        }
    }
    if worker_is_done {
        contain(panicked, || report(TaskEvent::WorkerDone(id)));
    }
    None
}

/// Runs what `message` asks of `callback`, taken out of the entry of `id`, keeping in `raised` its first panic. Answers what to tell whoever observes when that ends the task.
fn run(
    id: TaskId,
    home: Home,
    callback: Callback,
    message: Message,
    raised: &mut Option<PanicPayload>,
) -> Option<TaskEvent> {
    match (callback, message) {
        (Callback::Once(on_value), Message::Item(value)) => {
            count_delivery(id);
            let last: Last = Box::new(move || on_value(value));
            finish(id, TaskEnding::Delivered, Some(last), raised)
        }
        (Callback::Stream { mut item, end }, Message::Item(value)) => {
            count_delivery(id);
            let mut broke = None;
            // Given back inside its owner's scope, whose signals a component it disposed leaves standing until that closes: what it holds may write one as it is dropped.
            contain(raised, || {
                home.run(|| {
                    contain(&mut broke, || item(value));
                    give_back(id, Callback::Stream { item, end });
                });
            });
            raised.get_or_insert(broke?);
            finish(id, TaskEnding::CallbackPanicked, None, raised)
        }
        (unanswered @ Callback::Once(_), Message::End { panicked: unwound }) => {
            give_back(id, unanswered);
            finish(id, ending(unwound, TaskEnding::Unanswered), None, raised)
        }
        (Callback::Stream { item, end }, Message::End { panicked: unwound }) => {
            let last: Last = Box::new(move || {
                end();
                drop(item);
            });
            finish(
                id,
                ending(unwound, TaskEnding::Delivered),
                Some(last),
                raised,
            )
        }
    }
}

/// How a task ends once its worker is done, `returned` unless its work panicked.
fn ending(unwound: bool, returned: TaskEnding) -> TaskEnding {
    match unwound {
        true => TaskEnding::WorkPanicked,
        false => returned,
    }
}

fn count_delivery(id: TaskId) {
    TASKS.with(|t| {
        if let Some(task) = t.borrow_mut().pending.get_mut(&id) {
            task.delivered += 1;
        }
    });
}

/// Puts back the `callback` that was taken out of the entry of `id` to run, dropping it instead when the task ended meanwhile.
fn give_back(id: TaskId, callback: Callback) {
    let ended = TASKS.with(|t| match t.borrow_mut().pending.get_mut(&id) {
        Some(task) => {
            task.callback = Some(callback);
            None
        }
        None => Some(callback),
    });
    drop(ended);
}

/// Ends every task that belongs to one of `owners`, which are being torn down. A callback out running is left to whoever took it out, which drops it once it returns.
pub(crate) fn end_owned_by(owners: &[OwnerKey], panicked: &mut Option<PanicPayload>) {
    let owned: Vec<TaskId> = TASKS.with(|t| {
        let owned = &t.borrow().owned;
        if owned.is_empty() {
            return Vec::new();
        }
        let held = owners
            .iter()
            .filter_map(|key| owned.get(&OwnerId::from(*key)));
        held.flatten().copied().collect()
    });
    for id in owned {
        let origin = TASKS.with(|t| t.borrow().pending.get(&id).map(|task| task.origin));
        if end_contained(id, TaskEnding::OwnerGone, panicked)
            && let Some(origin) = origin
        {
            tracing::debug!(
                "the background work started at {} ended with the component that started it: to have it outlive that component, start it with `with_owner(page, || …)`, where `page` is the `current_owner()` of the one it belongs to, or with `detached(|| …)` for the whole application",
                origin.at
            );
        }
    }
}

/// Ends every task there is, detached ones included, then runs `f`, refusing any started from the first ending until `f` returns.
pub(crate) fn with_every_task_ended(f: impl FnOnce()) {
    let _refusing = Refusing::enter();
    let running: Vec<TaskId> = TASKS.with(|t| t.borrow().pending.keys().copied().collect());
    let mut panicked = None;
    for id in running {
        end_contained(id, TaskEnding::OwnerGone, &mut panicked);
    }
    contain(&mut panicked, f);
    resume_unless_unwinding(panicked);
}

/// Tells every running task's worker to stop, without ending the task.
pub(super) fn signal_workers() {
    TASKS.with(|t| {
        for task in t.borrow().pending.values() {
            task.canceled.store(true, Ordering::Relaxed);
        }
    });
}

/// Lets go of the mailbox, so a worker that posts from now on reaches nobody, and of whoever observes.
pub(super) fn forget() {
    let left = TASKS.with(|t| {
        let mut registry = t.borrow_mut();
        (
            std::mem::take(&mut registry.mailbox),
            std::mem::take(&mut registry.arrived),
            std::mem::take(&mut registry.observers),
        )
    });
    drop(left);
}

/// Every task and open stream of this thread that has not ended, in the order they were started.
pub fn running_tasks() -> Vec<TaskInfo> {
    let mut running: Vec<TaskInfo> = TASKS.with(|t| {
        let registry = t.borrow();
        registry
            .pending
            .iter()
            .map(|(id, task)| task.info(*id))
            .collect()
    });
    running.sort_unstable_by_key(|task| task.id);
    running
}

/// Ends the task `id` as [`Task::cancel`](crate::Task::cancel) does, answering whether it was still running.
pub fn cancel_task(id: TaskId) -> bool {
    end(id, TaskEnding::Canceled)
}

/// Runs `on` as each task of this thread starts and ends, and as its work is done, until the registration drops. It runs untracked, where it was registered, and may itself start and end tasks. Nothing is kept of what happened before: [`running_tasks`] says what is running already.
#[must_use = "dropping the registration stops it"]
pub fn observe_tasks(on: impl Fn(&TaskEvent) + 'static) -> TaskRegistration {
    let home = Home::here();
    let id = TASKS.with(|t| {
        let mut registry = t.borrow_mut();
        let id = registry.next_observer;
        registry.next_observer += 1;
        registry.observers.push(Observer {
            id,
            home,
            on: Rc::new(on),
        });
        id
    });
    TaskRegistration {
        id,
        _ui_thread_only: PhantomData,
    }
}

/// Holds an [`observe_tasks`]; dropping it stops the calls.
#[must_use = "dropping the registration stops it"]
pub struct TaskRegistration {
    id: u64,
    _ui_thread_only: PhantomData<*const ()>,
}

impl Drop for TaskRegistration {
    fn drop(&mut self) {
        let removed = TASKS.with(|t| {
            let observers = &mut t.borrow_mut().observers;
            let at = observers
                .iter()
                .position(|observer| observer.id == self.id)?;
            Some(observers.remove(at))
        });
        drop(removed);
    }
}

fn report(event: TaskEvent) {
    let observers = TASKS.with(|t| t.borrow().observers.clone());
    for observer in observers {
        observer.home.run(|| untracked(|| (observer.on)(&event)));
    }
}

#[cfg(test)]
#[path = "registry.test.rs"]
mod tests;
