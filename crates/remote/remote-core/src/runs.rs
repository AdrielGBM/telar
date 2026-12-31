//! [`Runs`]: the writes of a cache, from when they are run until they end, whichever component ran them.

use std::any::{Any, TypeId, type_name};
#[cfg(feature = "storage")]
use std::cell::OnceCell;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind};
use std::rc::{Rc, Weak};

use lifecycle_core::{peek_connection, use_app_returns, use_connection};
use reactive_core::{Task, Timer, accepts_tasks, batch, effect, run_after, spawn_future, untrack};
use rustc_hash::FxHashMap;

use crate::asking::{Asking, Tries};
use crate::cache::Leaves;
use crate::changed::Changed;
use crate::drafts::Draft;
use crate::family::Home;
use crate::mutation::{Handle, Mutate, MutationPolicy, sender_of};
#[cfg(feature = "storage")]
use crate::outbox::{Queue, clear_left};
#[cfg(feature = "panels")]
use crate::told;
use crate::told::Try;
use crate::{Activity, Drafts, Failure, Lane, LocalFuture, RemoteCache, RunId};

/// What is run is counted from here, so what another run of the application left comes before all of it.
const FIRST_RUN: u64 = 1 << 32;

/// How a run that was written down ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ended {
    Accepted,
    /// The server said no, or what sends it is broken.
    Refused,
    /// Nobody is to hear of it again.
    LetGo,
}

/// What is written down of a run that is to outlive the application.
pub(crate) trait Recorded {
    /// Whether what goes before it is known.
    fn may_be_sent(&self) -> bool;
    /// Waits until it is there for another process to find.
    fn written(&self) -> LocalFuture<()>;
    fn end(&self, how: Ended);
    /// What the run was given, as it is written.
    #[cfg(feature = "panels")]
    fn input(&self) -> Option<String>;
}

pub(crate) struct Runs {
    cache: RemoteCache,
    home: Home,
    count: Cell<u64>,
    #[cfg(feature = "storage")]
    /// How many of those another run left were taken over.
    resumed: Cell<u64>,
    #[cfg(feature = "storage")]
    queue: OnceCell<Rc<Queue>>,
    #[cfg(feature = "storage")]
    leaves: Leaves,
    /// Those that have yet to end, in the order they were run. The first of a lane is the one being sent.
    waiting: RefCell<Vec<Rc<dyn AnyRun>>>,
    /// What answers for a type in place of its own `send`.
    senders: RefCell<FxHashMap<TypeId, Rc<dyn Any>>>,
}

/// One write, whatever it is of.
trait AnyRun {
    fn at(&self) -> u64;
    fn lane(&self) -> Option<&Lane>;
    fn activity(&self) -> Activity;
    #[cfg(feature = "panels")]
    fn told(&self, is_first: bool) -> told::Write;
    #[cfg(feature = "storage")]
    fn drafts(&self) -> &[Box<dyn Draft>];
    /// Sends it unless it was already.
    fn go(self: Rc<Self>);
    fn hear(self: Rc<Self>, is_offline: bool);
    fn show_activity(&self);
    /// Ends it with no answer.
    fn abandon(self: Rc<Self>);
}

pub(crate) struct Run<M: Mutate> {
    pub(crate) at: u64,
    id: RunId,
    pub(crate) input: M,
    record: Option<Box<dyn Recorded>>,
    lane: Option<Lane>,
    policy: MutationPolicy<M>,
    runs: Weak<Runs>,
    handle: Weak<Handle<M>>,
    asked_at: &'static Location<'static>,
    drafts: Vec<Box<dyn Draft>>,
    asking: Cell<Asking>,
    has_begun: Cell<bool>,
    is_over: Cell<bool>,
    request: Cell<Option<Task>>,
    rest: RefCell<Option<Timer>>,
}

fn is_offline() -> bool {
    !peek_connection().may_answer()
}

impl Runs {
    pub(crate) fn new(cache: RemoteCache, home: Home, leaves: Leaves) -> Rc<Self> {
        #[cfg(not(feature = "storage"))]
        let _ = leaves;
        let runs = Rc::new(Self {
            cache,
            home,
            count: Cell::new(FIRST_RUN),
            #[cfg(feature = "storage")]
            resumed: Cell::new(0),
            #[cfg(feature = "storage")]
            queue: OnceCell::new(),
            #[cfg(feature = "storage")]
            leaves,
            waiting: RefCell::default(),
            senders: RefCell::default(),
        });
        let followed = Rc::downgrade(&runs);
        home.enter(|| {
            effect(move || {
                let is_offline = !use_connection().may_answer();
                // Another process of the application may have ended meanwhile, and left what it was to send.
                use_app_returns();
                if let Some(runs) = followed.upgrade() {
                    untrack(|| {
                        runs.each(|run| run.hear(is_offline));
                        #[cfg(feature = "storage")]
                        if let Some(queue) = runs.queue.get() {
                            queue.look();
                        }
                    });
                }
            });
        });
        runs
    }

    pub(crate) fn send_through(&self, of: TypeId, sender: Rc<dyn Any>) {
        let before = self.senders.borrow_mut().insert(of, sender);
        drop(before);
    }

    pub(crate) fn start<M: Mutate>(
        self: &Rc<Self>,
        input: M,
        handle: Weak<Handle<M>>,
        asked_at: &'static Location<'static>,
    ) {
        self.count.set(self.count.get() + 1);
        let at = self.count.get();
        // Before it is written down, since an edit that panics has it not run at all.
        let drafts = self.drafted(&input, at);
        let (id, record) = self.record(&input, asked_at);
        self.add(Run {
            handle,
            record,
            ..self.made(input, id, at, drafts, asked_at)
        });
    }

    /// Writes `input` down if its runs are to outlive the application.
    #[cfg(feature = "storage")]
    fn record<M: Mutate>(
        self: &Rc<Self>,
        input: &M,
        at: &'static Location<'static>,
    ) -> (RunId, Option<Box<dyn Recorded>>) {
        let written = M::policy().outbox.and_then(|outbox| {
            let queue = self.queue();
            queue.know(outbox, at);
            queue.write(outbox, input)
        });
        match written {
            Some((id, written)) => (id, Some(Box::new(written))),
            None => (RunId::random(), None),
        }
    }

    #[cfg(not(feature = "storage"))]
    fn record<M: Mutate>(
        self: &Rc<Self>,
        _: &M,
        _: &'static Location<'static>,
    ) -> (RunId, Option<Box<dyn Recorded>>) {
        (RunId::random(), None)
    }

    #[cfg(feature = "storage")]
    pub(crate) fn queue(self: &Rc<Self>) -> &Rc<Queue> {
        self.queue
            .get_or_init(|| Queue::new(self, self.home, self.leaves))
    }

    /// Sends what another run of the application left as `record`, before all that was run since.
    #[cfg(feature = "storage")]
    pub(crate) fn resume<M: Mutate>(
        self: &Rc<Self>,
        input: M,
        id: RunId,
        record: Box<dyn Recorded>,
        asked_at: &'static Location<'static>,
    ) {
        self.resumed.set(self.resumed.get() + 1);
        let at = self.resumed.get();
        let drafts = self.drafted(&input, at);
        self.add(Run {
            record: Some(record),
            ..self.made(input, id, at, drafts, asked_at)
        });
    }

    fn made<M: Mutate>(
        self: &Rc<Self>,
        input: M,
        id: RunId,
        at: u64,
        drafts: Vec<Box<dyn Draft>>,
        asked_at: &'static Location<'static>,
    ) -> Run<M> {
        let policy = M::policy();
        Run {
            at,
            id,
            lane: input.lane(),
            input,
            record: None,
            asking: Cell::new(Asking::new(
                policy.needs_network && self.home.enter(is_offline),
            )),
            policy,
            runs: Rc::downgrade(self),
            handle: Weak::new(),
            asked_at,
            drafts,
            has_begun: Cell::new(false),
            is_over: Cell::new(false),
            request: Cell::new(None),
            rest: RefCell::new(None),
        }
    }

    /// Puts `run` in its place among those that wait, and sends it if nothing goes before it.
    fn add<M: Mutate>(self: &Rc<Self>, run: Run<M>) {
        let run = Rc::new(run);
        {
            let mut waiting = self.waiting.borrow_mut();
            let place = waiting.partition_point(|other| other.at() < run.at);
            waiting.insert(place, Rc::clone(&run) as _);
        }
        batch(|| {
            if self.is_first(&*run) {
                Rc::clone(&run).go();
            }
            if let Some(handle) = run.handle.upgrade() {
                handle.began(run);
            }
        });
    }

    /// Sends the first of every lane that is not being sent.
    #[cfg(feature = "storage")]
    pub(crate) fn go_on(&self) {
        self.each(|run| {
            if self.is_first(&*run) {
                run.go();
            }
        });
    }

    /// Shows what `input` drafts. An edit that panics is raised with nothing of it left, and the write is not sent.
    fn drafted<M: Mutate>(&self, input: &M, at: u64) -> Vec<Box<dyn Draft>> {
        let mut drafts = Drafts { made: Vec::new() };
        input.draft(&mut drafts);
        let made = drafts.made;
        let shown = catch_unwind(AssertUnwindSafe(|| {
            batch(|| made.iter().for_each(|draft| draft.make(self.cache, at)));
        }));
        if let Err(panicked) = shown {
            batch(|| {
                self.settle_drafts(&made, at, false);
                self.resume_drafted(&made);
            });
            resume_unwind(panicked);
        }
        made
    }

    #[cfg(feature = "storage")]
    /// Shows what those that have yet to end draft of `key`, which was not held as they were run and holds now what was there before them.
    pub(crate) fn redraft<K: crate::Fetch>(&self, key: &K) {
        self.each(|run| {
            for draft in run.drafts() {
                draft.make_on(self.cache, run.at(), key);
            }
        });
    }

    fn settle_drafts(&self, drafts: &[Box<dyn Draft>], at: u64, is_accepted: bool) {
        for draft in drafts {
            draft.settle(self.cache, at, is_accepted);
        }
    }

    fn resume_drafted(&self, drafts: &[Box<dyn Draft>]) {
        for draft in drafts {
            draft.resume(self.cache);
        }
    }

    /// Ends every run with no answer, as when somebody signs out.
    pub(crate) fn clear(&self) {
        let waiting = self.waiting.take();
        for run in waiting {
            run.abandon();
        }
    }

    /// [`clear`](Self::clear), with what other runs of the application left to be sent.
    #[cfg(feature = "storage")]
    pub(crate) fn clear_all(self: &Rc<Self>) {
        self.clear();
        match self.queue.get() {
            Some(queue) => queue.clear(),
            None => clear_left(self.home, self.leaves),
        }
    }

    fn each(&self, tell: impl Fn(Rc<dyn AnyRun>)) {
        let waiting = self.waiting.borrow().clone();
        batch(|| waiting.into_iter().for_each(tell));
    }

    /// The one being sent of the lane `run` is in, itself if it is in none.
    fn first_of(&self, run: &dyn AnyRun) -> Option<Rc<dyn AnyRun>> {
        let waiting = self.waiting.borrow();
        let is_ahead = |other: &&Rc<dyn AnyRun>| match run.lane() {
            Some(lane) => other.lane() == Some(lane),
            None => other.at() == run.at(),
        };
        waiting.iter().find(is_ahead).cloned()
    }

    /// How every write stands.
    #[cfg(feature = "panels")]
    pub(crate) fn told(&self) -> Vec<told::Write> {
        let waiting = self.waiting.borrow().clone();
        let writes = waiting.iter().map(|run| run.told(self.is_first(&**run)));
        #[cfg(feature = "storage")]
        let writes = writes.chain(self.queue.get().into_iter().flat_map(|queue| queue.told()));
        writes.collect()
    }

    fn is_first(&self, run: &dyn AnyRun) -> bool {
        self.first_of(run)
            .is_some_and(|first| first.at() == run.at())
    }

    /// Takes `run` out and sends what waited behind it.
    fn end(&self, run: &dyn AnyRun) {
        self.waiting
            .borrow_mut()
            .retain(|other| other.at() != run.at());
        if run.lane().is_some()
            && let Some(next) = self.first_of(run)
        {
            next.go();
        }
        self.show_lane(run.lane());
    }

    /// Those behind the first of a lane say what is done about it.
    fn show_lane(&self, lane: Option<&Lane>) {
        let waiting = self.waiting.borrow().clone();
        for run in waiting {
            if lane.is_some() && run.lane() == lane {
                run.show_activity();
            }
        }
    }
}

impl<M: Mutate> Run<M> {
    /// What is being done about it, or about the one it waits behind.
    pub(crate) fn shown_activity(&self) -> Activity {
        let runs = self.runs.upgrade();
        let first = runs.and_then(|runs| runs.first_of(self));
        first.map_or(Activity::Idle, |first| first.activity())
    }

    fn step<R>(&self, step: impl FnOnce(&mut Asking) -> R) -> R {
        let mut asking = self.asking.get();
        let next = step(&mut asking);
        self.asking.set(asking);
        next
    }

    fn send(self: &Rc<Self>) {
        let Some(runs) = self.runs.upgrade() else {
            return;
        };
        self.rest.take();
        let (run, senders) = (Rc::clone(self), Rc::downgrade(&runs));
        let sent = async move {
            if let Some(record) = &run.record {
                record.written().await;
            }
            if crate::page::is_written() {
                return std::future::pending().await;
            }
            let held = senders
                .upgrade()
                .and_then(|runs| runs.senders.borrow().get(&TypeId::of::<M>()).cloned());
            sender_of::<M>(held)(run.input.clone(), run.id).await
        };
        let request = Request {
            run: Some(Rc::clone(self)),
            told: Some(runs.cache.witnessed().begin("Send", || {
                #[cfg(feature = "panels")]
                let name = told::short_name::<M>().to_owned();
                #[cfg(not(feature = "panels"))]
                let name = String::new();
                [name, self.id.to_string()]
            })),
        };
        let task = runs
            .home
            .enter(|| spawn_future(sent, move |outcome| request.answer(outcome)));
        let task = task.named(type_name::<M>()).with_origin(self.asked_at);
        self.request.set(Some(task));
    }

    fn answer(self: &Rc<Self>, outcome: Result<M::Output, M::Error>) {
        self.request.take();
        let Some(runs) = self.runs.upgrade() else {
            return;
        };
        if let Err(error) = &outcome {
            let retry = error.retry();
            if let Some(rest) = self.step(|asking| asking.fail(retry, &self.tries())) {
                let run = Rc::downgrade(self);
                let over = move || {
                    if let Some(run) = run.upgrade()
                        && run.step(Asking::end_rest)
                    {
                        run.send();
                    }
                };
                let rest = runs.home.enter(|| run_after(rest, over));
                self.rest.replace(Some(rest));
                self.show();
                return;
            }
        }
        let how = match outcome {
            Ok(_) => Ended::Accepted,
            Err(_) => Ended::Refused,
        };
        self.end(&runs, Some(outcome.map(Rc::new)), how);
    }

    /// One that outlives the application is tried for as long as it takes.
    fn tries(&self) -> Tries {
        Tries {
            limit: self.policy.tries.limit.filter(|_| self.record.is_none()),
            ..self.policy.tries
        }
    }

    /// Ends the run, telling what it changed before anybody hears of it. With no answer nobody knows whether it was applied: what it drafted is asked for again, and nothing else is said of it.
    fn end(
        self: &Rc<Self>,
        runs: &Rc<Runs>,
        outcome: Option<Result<Rc<M::Output>, M::Error>>,
        how: Ended,
    ) {
        // The surface the cache was of may be going, with everything in it.
        if self.is_over.replace(true) || !runs.home.is_alive() {
            return;
        }
        let changed = batch(|| {
            if let Some(record) = &self.record {
                record.end(how);
            }
            // Before what the write says of the data, which may put the server's own in place of it.
            runs.settle_drafts(&self.drafts, self.at, matches!(outcome, Some(Ok(_))));
            let changed = outcome.as_ref().map(|outcome| {
                let mut changed = Changed {
                    cache: runs.cache,
                    at: self.asked_at,
                };
                let outcome = outcome.as_ref().map(|output| &**output);
                catch_unwind(AssertUnwindSafe(|| {
                    self.input.changes(outcome, &mut changed);
                }))
            });
            runs.resume_drafted(&self.drafts);
            self.step(Asking::end);
            runs.end(&**self);
            if let Some(handle) = self.handle.upgrade() {
                handle.ended(self, outcome.as_ref());
            }
            changed
        });
        if let (Some(handle), Some(outcome)) = (self.handle.upgrade(), &outcome) {
            handle.tell(outcome);
        }
        if let Some(Err(panicked)) = changed {
            resume_unwind(panicked);
        }
    }

    /// Has whoever ran it, or something behind it, see what is done about it now.
    fn show(&self) {
        if let Some(rest) = &*self.rest.borrow() {
            match self.asking.get().rest_is_paused() {
                true => rest.pause(),
                false => rest.resume(),
            }
        }
        batch(|| {
            self.show_activity();
            if let Some(runs) = self.runs.upgrade() {
                runs.show_lane(self.lane.as_ref());
            }
        });
    }
}

impl<M: Mutate> AnyRun for Run<M> {
    fn at(&self) -> u64 {
        self.at
    }

    fn lane(&self) -> Option<&Lane> {
        self.lane.as_ref()
    }

    #[cfg(feature = "panels")]
    fn told(&self, is_first: bool) -> told::Write {
        told::Write {
            name: told::short_name::<M>().to_owned(),
            id: self.id,
            standing: match is_first {
                true => told::WriteStanding::First(self.activity()),
                false => told::WriteStanding::Behind,
            },
            input: self.record.as_ref().and_then(|record| record.input()),
            again: None,
        }
    }

    fn activity(&self) -> Activity {
        let asking = self.asking.get();
        match self.has_begun.get() {
            true => asking.activity(),
            // It is about to be, once what goes before it is known.
            false if asking.rest_is_paused() => Activity::Waiting,
            false => Activity::Fetching,
        }
    }

    #[cfg(feature = "storage")]
    fn drafts(&self) -> &[Box<dyn Draft>] {
        &self.drafts
    }

    fn go(self: Rc<Self>) {
        let may_be_sent = self
            .record
            .as_ref()
            .is_none_or(|record| record.may_be_sent());
        if may_be_sent && !self.has_begun.replace(true) && self.step(Asking::start) {
            self.send();
        }
    }

    fn hear(self: Rc<Self>, is_offline: bool) {
        if !self.policy.needs_network || self.is_over.get() {
            return;
        }
        match is_offline {
            true => self.step(Asking::go_offline),
            false => {
                if self.step(Asking::go_online) {
                    self.send();
                }
            }
        }
        self.show();
    }

    fn show_activity(&self) {
        if let Some(handle) = self.handle.upgrade() {
            handle.show_activity();
        }
    }

    fn abandon(self: Rc<Self>) {
        let (request, rest) = (self.request.take(), self.rest.take());
        if let Some(runs) = self.runs.upgrade() {
            self.end(&runs, None, Ended::LetGo);
        }
        drop(rest);
        if let Some(request) = request {
            request.cancel();
        }
    }
}

/// One try, held by what hears its answer: it is dropped however the try ends, and says so when that was without an answer.
struct Request<M: Mutate> {
    run: Option<Rc<Run<M>>>,
    told: Option<Try>,
}

impl<M: Mutate> Request<M> {
    fn answer(mut self, outcome: Result<M::Output, M::Error>) {
        if let Some(told) = self.told.take() {
            told.end(outcome.is_ok());
        }
        if let Some(run) = self.run.take() {
            run.answer(outcome);
        }
    }
}

impl<M: Mutate> Drop for Request<M> {
    fn drop(&mut self) {
        // Everything is being ended, and the cache with the rest.
        let run = self.run.take().filter(|_| accepts_tasks());
        if let Some(run) = run
            && let Some(runs) = run.runs.upgrade()
        {
            run.request.take();
            run.end(&runs, None, Ended::Refused);
        }
    }
}
