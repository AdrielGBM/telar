//! [`Queue`]: the runs of a cache that are written down, those of this process and those another one left.

use std::any::{TypeId, type_name};
use std::cell::{Cell, OnceCell, RefCell};
use std::panic::Location;
use std::rc::{Rc, Weak};
use std::time::Duration;

use reactive_core::{AnswerSender, RwSignal, answer, batch, signal, spawn_future, wall_now};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

#[cfg(not(target_arch = "wasm32"))]
use std::time::UNIX_EPOCH;
#[cfg(target_arch = "wasm32")]
use web_time::UNIX_EPOCH;

use super::Outbox;
use super::place::{self, Claim, OutboxPlace};
use crate::cache::Leaves;
use crate::family::Home;
use crate::runs::{Ended, Recorded, Runs};
#[cfg(feature = "panels")]
use crate::told;
use crate::{ByteStore, LocalFuture, Mutate, RunId, StoreKey};

/// The kind every record is under.
const KIND: &str = "run";

/// A run as it is written down, under its own name.
#[derive(Clone, Serialize, Deserialize)]
struct Record {
    /// What the mutation is written as.
    name: String,
    version: u32,
    /// When it was run, in milliseconds since 1970, and which of its process it was, which is the order they are sent in.
    at: (u64, u64),
    input: String,
    is_refused: bool,
}

fn key_of(run: RunId) -> StoreKey {
    StoreKey::new(KIND, run.to_string())
}

/// Something that happens once, waited for by whoever asks.
#[derive(Default)]
struct Once {
    has_happened: Cell<bool>,
    waiting: RefCell<Vec<AnswerSender<()>>>,
}

impl Once {
    fn happen(&self) {
        self.has_happened.set(true);
        for waiting in self.waiting.take() {
            waiting.send(());
        }
    }

    async fn wait(&self) {
        if !self.has_happened.get() {
            let (happened, waiting) = answer();
            self.waiting.borrow_mut().push(happened);
            let _ = waiting.await;
        }
    }
}

/// One run that is written down.
pub(crate) struct Written {
    queue: Weak<Queue>,
    run: RunId,
    record: Record,
    claim: RefCell<Option<Claim>>,
    is_written: Once,
}

/// What answers for one type of mutation, by the name its runs are written under.
trait Known {
    fn of(&self) -> TypeId;
    fn named(&self) -> &'static str;
    /// Sends the run `written` is of. Answers whether what it was given could be read.
    fn resume(&self, runs: &Rc<Runs>, written: &Rc<Written>) -> bool;
    /// Runs what `record` was given anew. Answers likewise.
    fn run_again(&self, runs: &Rc<Runs>, record: &Record) -> bool;
}

struct Type<M: Mutate> {
    outbox: Outbox<M>,
    at: &'static Location<'static>,
}

impl<M: Mutate> Known for Type<M> {
    fn of(&self) -> TypeId {
        TypeId::of::<M>()
    }

    fn named(&self) -> &'static str {
        type_name::<M>()
    }

    fn resume(&self, runs: &Rc<Runs>, written: &Rc<Written>) -> bool {
        let record = &written.record;
        let input = self.outbox.read(record.version, &record.input);
        let is_read = input.is_some();
        if let Some(input) = input {
            runs.resume(input, written.run, Box::new(Rc::clone(written)), self.at);
        }
        is_read
    }

    fn run_again(&self, runs: &Rc<Runs>, record: &Record) -> bool {
        let input = self.outbox.read(record.version, &record.input);
        let is_read = input.is_some();
        if let Some(input) = input {
            runs.start(input, Weak::new(), self.at);
        }
        is_read
    }
}

pub(crate) struct Queue {
    home: Home,
    runs: Weak<Runs>,
    leaves: Leaves,
    place: OnceCell<OutboxPlace>,
    known: RefCell<FxHashMap<&'static str, Rc<dyn Known>>>,
    /// Every run of this process or taken over by it, which looking for others passes by.
    own: RefCell<FxHashSet<RunId>>,
    count: Cell<u64>,
    /// Whether what was left before has been looked for: what is run meanwhile is sent after it.
    has_looked: Cell<bool>,
    is_looking: Cell<bool>,
    clears: Cell<u64>,
    /// Those of a name nothing answers for yet.
    unknown: RefCell<Vec<Rc<Written>>>,
    refused: RwSignal<Vec<Rc<Written>>>,
}

impl Queue {
    pub(crate) fn new(runs: &Rc<Runs>, home: Home, leaves: Leaves) -> Rc<Self> {
        let queue = Rc::new(Self {
            home,
            runs: Rc::downgrade(runs),
            leaves,
            place: OnceCell::new(),
            known: RefCell::default(),
            own: RefCell::default(),
            count: Cell::new(0),
            has_looked: Cell::new(false),
            is_looking: Cell::new(false),
            clears: Cell::new(0),
            unknown: RefCell::default(),
            refused: home.enter(|| signal(Vec::new())),
        });
        queue.look();
        queue
    }

    /// Asked for from a task alone, since an application may use its cache before the runner says where its files go.
    fn place(&self) -> &OutboxPlace {
        self.place.get_or_init(|| place::of(self.leaves))
    }

    fn spawn(self: &Rc<Self>, work: impl Future<Output = ()> + 'static) {
        self.home
            .enter(|| spawn_future(work, |()| {}).named("telar::remote::Outbox"));
    }

    /// Has `outbox` answer for its name, and sends what was left under it.
    pub(crate) fn know<M: Mutate>(
        self: &Rc<Self>,
        outbox: Outbox<M>,
        at: &'static Location<'static>,
    ) {
        let known = self.known.borrow().get(outbox.name).cloned();
        if let Some(known) = known {
            assert!(
                known.of() == TypeId::of::<M>(),
                "`{}` names both {} and {}: the runs of a mutation are written under a name of its own",
                outbox.name,
                known.named(),
                type_name::<M>()
            );
            return;
        }
        let known = Rc::new(Type { outbox, at });
        self.known.borrow_mut().insert(outbox.name, known);
        let (now_known, unknown) = self
            .unknown
            .take()
            .into_iter()
            .partition(|written| written.record.name == outbox.name);
        self.unknown.replace(unknown);
        self.take_in(now_known);
    }

    /// Writes `input` down as a run of its own, `None` for one that cannot be.
    pub(crate) fn write<M: Mutate>(
        self: &Rc<Self>,
        outbox: Outbox<M>,
        input: &M,
    ) -> Option<(RunId, Rc<Written>)> {
        let input = (outbox.write)(input)
            .inspect_err(|error| {
                tracing::error!(
                    "a run of {} cannot be written down, so it ends with the application: {error}",
                    type_name::<M>()
                );
            })
            .ok()?;
        let nth = self.count.get() + 1;
        self.count.set(nth);
        let run = RunId::random();
        self.own.borrow_mut().insert(run);
        let since = wall_now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO);
        let written = Rc::new(Written {
            queue: Rc::downgrade(self),
            run,
            record: Record {
                name: outbox.name.to_owned(),
                version: outbox.version,
                at: (since.as_millis().try_into().unwrap_or(u64::MAX), nth),
                input,
                is_refused: false,
            },
            claim: RefCell::new(None),
            is_written: Once::default(),
        });
        let (queue, writing) = (Rc::clone(self), Rc::clone(&written));
        self.spawn(async move {
            let claim = queue.place().claim(run.to_string()).await;
            writing.claim.replace(claim);
            queue.put(run, &writing.record).await;
            writing.is_written.happen();
        });
        Some((run, written))
    }

    async fn put(&self, run: RunId, record: &Record) {
        if let Ok(bytes) = serde_json::to_vec(record) {
            self.place().store.write(&key_of(run), bytes).await;
        }
    }

    /// Looks for the runs other processes left, those no living one is sending.
    pub(crate) fn look(self: &Rc<Self>) {
        if self.is_looking.replace(true) {
            return;
        }
        let (queue, clears) = (Rc::clone(self), self.clears.get());
        self.spawn(async move {
            let left = queue.left().await;
            queue.is_looking.set(false);
            match queue.clears.get() == clears {
                true => queue.take_in(left),
                false => left.iter().for_each(|written| written.end(Ended::LetGo)),
            }
            queue.has_looked.set(true);
            if let Some(runs) = queue.runs.upgrade() {
                runs.go_on();
            }
        });
    }

    async fn left(self: &Rc<Self>) -> Vec<Rc<Written>> {
        let place = self.place();
        let mut left = Vec::new();
        for key in place.store.keys(KIND).await {
            let Some(run) = RunId::parse(&key.name) else {
                continue;
            };
            if self.own.borrow().contains(&run) {
                continue;
            }
            let Some(claim) = place.claim(key.name.clone()).await else {
                continue;
            };
            // Read once it is claimed: whoever held it may have seen it through.
            let Some(bytes) = place.store.read(&key).await else {
                claim.finish();
                continue;
            };
            match serde_json::from_slice::<Record>(&bytes) {
                Ok(record) => left.push(self.found(run, record, claim)),
                Err(error) => {
                    tracing::error!("the run {run} left to be sent cannot be read: {error}");
                }
            }
        }
        left.sort_by_key(|written| written.record.at);
        left
    }

    fn found(self: &Rc<Self>, run: RunId, record: Record, claim: Claim) -> Rc<Written> {
        self.own.borrow_mut().insert(run);
        let written = Written {
            queue: Rc::downgrade(self),
            run,
            record,
            claim: RefCell::new(Some(claim)),
            is_written: Once::default(),
        };
        written.is_written.happen();
        Rc::new(written)
    }

    /// Sends each of `left`, or lists it among those refused.
    fn take_in(self: &Rc<Self>, left: Vec<Rc<Written>>) {
        let Some(runs) = self.runs.upgrade() else {
            return;
        };
        batch(|| {
            for written in left {
                let known = self.known.borrow().get(&*written.record.name).cloned();
                match known {
                    _ if written.record.is_refused => self.list_refused(written),
                    None => {
                        tracing::warn!(
                            "the run {} of `{}` was left to be sent and nothing resumes it",
                            written.run,
                            written.record.name
                        );
                        self.unknown.borrow_mut().push(written);
                    }
                    Some(known) => {
                        if !known.resume(&runs, &written) {
                            tracing::warn!(
                                "the run {} of `{}` was left in version {}, which nothing reads, so it is not sent",
                                written.run,
                                written.record.name,
                                written.record.version
                            );
                            written.end(Ended::Refused);
                        }
                    }
                }
            }
        });
    }

    /// How those that are written down and not sent stand.
    #[cfg(feature = "panels")]
    pub(crate) fn told(&self) -> Vec<told::Write> {
        let told = |written: &Rc<Written>, standing| told::Write {
            name: written.record.name.clone(),
            id: written.run,
            standing,
            input: Some(written.record.input.clone()),
            again: (standing == told::WriteStanding::Refused).then(|| {
                let (again, gone) = (
                    RefusedRun(Rc::clone(written)),
                    RefusedRun(Rc::clone(written)),
                );
                [
                    Rc::new(move || again.retry()) as Rc<dyn Fn()>,
                    Rc::new(move || gone.discard()),
                ]
            }),
        };
        let (refused, unknown) = (self.refused.peek(), self.unknown.borrow());
        let refused = refused
            .iter()
            .map(|written| told(written, told::WriteStanding::Refused));
        let unknown = unknown
            .iter()
            .map(|written| told(written, told::WriteStanding::Unresumed));
        refused.chain(unknown).collect()
    }

    fn list_refused(&self, written: Rc<Written>) {
        self.refused.update(|refused| refused.push(written));
    }

    fn unlist(&self, run: RunId) {
        self.refused
            .update(|refused| refused.retain(|written| written.run != run));
    }

    /// Lets go of every run there is, whoever left it.
    pub(crate) fn clear(self: &Rc<Self>) {
        self.clears.set(self.clears.get() + 1);
        let mut left = self.unknown.take();
        left.extend(self.refused.peek());
        self.refused.set(Vec::new());
        for written in left {
            written.end(Ended::LetGo);
        }
        let queue = Rc::clone(self);
        self.spawn(async move {
            let is_own = |run: &RunId| queue.own.borrow().contains(run);
            remove_all(&*queue.place().store, is_own).await;
        });
    }
}

/// Removes every run that was written down but those `is_own` answers for, which are ended one by one.
async fn remove_all(store: &dyn ByteStore, is_own: impl Fn(&RunId) -> bool) {
    for key in store.keys(KIND).await {
        if !RunId::parse(&key.name).is_some_and(|run| is_own(&run)) {
            store.remove(&key).await;
        }
    }
}

/// Lets go of every run left where `leaves` says, for a cache that has sent none.
pub(crate) fn clear_left(home: Home, leaves: Leaves) {
    let work = async move { remove_all(&*place::of(leaves).store, |_| false).await };
    home.enter(|| spawn_future(work, |()| {}).named("telar::remote::Outbox"));
}

impl Written {
    fn end(self: &Rc<Self>, how: Ended) {
        let Some(queue) = self.queue.upgrade() else {
            return;
        };
        if how == Ended::Refused {
            queue.list_refused(Rc::clone(self));
        }
        let (written, ending) = (Rc::clone(self), Rc::clone(&queue));
        queue.spawn(async move {
            // After the record it takes the place of.
            written.is_written.wait().await;
            if how == Ended::Refused {
                let record = Record {
                    is_refused: true,
                    ..written.record.clone()
                };
                ending.put(written.run, &record).await;
                return;
            }
            ending.place().store.remove(&key_of(written.run)).await;
            if let Some(claim) = written.claim.take() {
                claim.finish();
            }
            ending.own.borrow_mut().remove(&written.run);
        });
    }
}

impl Recorded for Rc<Written> {
    fn may_be_sent(&self) -> bool {
        self.queue
            .upgrade()
            .is_none_or(|queue| queue.has_looked.get())
    }

    fn written(&self) -> LocalFuture<()> {
        let written = Rc::clone(self);
        Box::pin(async move { written.is_written.wait().await })
    }

    fn end(&self, how: Ended) {
        Written::end(self, how);
    }

    #[cfg(feature = "panels")]
    fn input(&self) -> Option<String> {
        Some(self.record.input.clone())
    }
}

/// A run that is not sent any more: the server refused it, or nothing reads what it was given. [`RemoteCache::refused_runs`](crate::RemoteCache::refused_runs) lists them, for the application to say so and have somebody decide.
#[derive(Clone)]
pub struct RefusedRun(Rc<Written>);

/// Two are equal when they are the same run.
impl PartialEq for RefusedRun {
    fn eq(&self, other: &Self) -> bool {
        self.0.run == other.0.run
    }
}

impl Eq for RefusedRun {}

impl std::fmt::Debug for RefusedRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefusedRun")
            .field("id", &self.0.run)
            .field("name", &self.0.record.name)
            .finish()
    }
}

impl RefusedRun {
    /// Every one of `queue`, following it.
    pub(crate) fn all_of(queue: &Queue) -> Vec<Self> {
        queue.refused.get().into_iter().map(Self).collect()
    }

    /// Which run it is, as the server was told, and what a list names its row by.
    pub fn id(&self) -> RunId {
        self.0.run
    }

    /// What its mutation is [written as](Outbox::named).
    pub fn name(&self) -> &str {
        &self.0.record.name
    }

    /// What it was given, `None` for a run of another mutation or in a version nothing reads.
    pub fn input<M: Mutate>(&self) -> Option<M> {
        let outbox = M::policy().outbox?;
        let record = &self.0.record;
        match outbox.name == record.name {
            true => outbox.read(record.version, &record.input),
            false => None,
        }
    }

    /// Runs it again, as a run of its own: the server is told it is another. It stays where it is if nothing reads what it was given.
    pub fn retry(&self) {
        let Some(queue) = self.0.queue.upgrade() else {
            return;
        };
        let known = queue.known.borrow().get(self.name()).cloned();
        if let (Some(known), Some(runs)) = (known, queue.runs.upgrade()) {
            batch(|| {
                if known.run_again(&runs, &self.0.record) {
                    self.discard();
                }
            });
        }
    }

    /// Lets go of it for good.
    pub fn discard(&self) {
        if let Some(queue) = self.0.queue.upgrade() {
            queue.unlist(self.0.run);
            self.0.end(Ended::LetGo);
        }
    }
}
