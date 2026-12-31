//! [`Mutate`]: a write, declared by the type of what it is given, and [`mutation`], which runs it from a component.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::panic::Location;
use std::rc::Rc;

use reactive_core::{
    Kept, OwnerId, RwSignal, SurfaceHandle, current_surface, enter_surface_if_alive,
    owner_in_force, owner_is_alive, signal, with_owner,
};

#[cfg(feature = "storage")]
use crate::Outbox;
use crate::asking::Tries;
use crate::changed::Changed;
use crate::runs::Run;
use crate::{Activity, Drafts, Failure, Lane, RemoteCache, RunId, remote_cache};

/// A write to a server, declared by the type of what it is given: how it is sent, and what it leaves out of date.
///
/// ```
/// use telar_remote_core::{Changed, Lane, Mutate, RunId};
/// # use std::convert::Infallible;
/// # use telar_remote_core::Fetch;
/// # #[derive(Clone, PartialEq, Eq, Hash)]
/// # struct Todos;
/// # impl Fetch for Todos {
/// #     type Data = Vec<String>;
/// #     type Error = Infallible;
/// #     async fn fetch(self) -> Result<Vec<String>, Infallible> { Ok(Vec::new()) }
/// # }
/// # async fn put(_: u32, _: String, _: RunId) -> Result<(), Infallible> { Ok(()) }
///
/// #[derive(Clone)]
/// struct RenameTodo {
///     id: u32,
///     title: String,
/// }
///
/// impl Mutate for RenameTodo {
///     type Output = ();
///     type Error = Infallible;
///
///     async fn send(self, run: RunId) -> Result<(), Infallible> {
///         put(self.id, self.title, run).await
///     }
///
///     fn changes(&self, _: Result<&(), &Infallible>, changed: &mut Changed) {
///         changed.all::<Todos>();
///     }
///
///     fn lane(&self) -> Option<Lane> {
///         Some(Lane::of(self.id))
///     }
/// }
/// ```
pub trait Mutate: Clone + 'static {
    /// What the server answers.
    type Output: 'static;

    /// Why it may refuse.
    type Error: Failure;

    /// Sends it. The future is polled on the UI thread, so nothing in it has to be `Send`. `run` is the same for every try of one run, for a server to tell a repeat by. An `async fn` implements it.
    fn send(self, run: RunId) -> impl Future<Output = Result<Self::Output, Self::Error>> + 'static;

    /// Says what of the data held is no longer true. Called once the server has answered, and once it is known that it will not, since a write whose answer was lost may have been applied. An empty body says that nothing is.
    fn changes(&self, outcome: Result<&Self::Output, &Self::Error>, changed: &mut Changed);

    /// Shows it before it is sent, if it is to be seen at once: see [`Drafts`]. By default nothing is shown until the server has answered.
    fn draft(&self, drafts: &mut Drafts) {
        let _ = drafts;
    }

    /// What it waits behind: runs with an equal lane go one at a time, in order. By default it waits behind nothing.
    fn lane(&self) -> Option<Lane> {
        None
    }

    /// Whether it is tried again, and whether it waits for a network: [`MutationPolicy::new`] unless it says otherwise.
    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new()
    }
}

/// How a mutation is sent.
pub struct MutationPolicy<M: Mutate> {
    pub(crate) tries: Tries,
    pub(crate) needs_network: bool,
    #[cfg(feature = "storage")]
    pub(crate) outbox: Option<Outbox<M>>,
    _of: PhantomData<fn(M)>,
}

// Hand-written, because `#[derive]` would bound these on `M`, which names whose policy it is.
impl<M: Mutate> fmt::Debug for MutationPolicy<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut policy = f.debug_struct("MutationPolicy");
        policy
            .field("tries", &self.tries)
            .field("needs_network", &self.needs_network);
        #[cfg(feature = "storage")]
        policy.field("outbox", &self.outbox);
        policy.finish()
    }
}

impl<M: Mutate> Clone for MutationPolicy<M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M: Mutate> Copy for MutationPolicy<M> {}

impl<M: Mutate> Default for MutationPolicy<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Mutate> MutationPolicy<M> {
    /// Sent once, as soon as there is a network. One that fails is not sent again, since it may have been applied and may not be safe to repeat.
    pub const fn new() -> Self {
        Self {
            tries: Tries::at_most(0),
            needs_network: true,
            #[cfg(feature = "storage")]
            outbox: None,
            _of: PhantomData,
        }
    }

    /// How many times in a row it is sent again when its [`Failure`] says it may answer later, resting as a resource does. For a server that recognizes a [`RunId`] it was handed before, or a write that comes to the same done twice.
    pub const fn retries(mut self, times: u32) -> Self {
        self.tries = Tries::at_most(times);
        self
    }

    /// It is sent with no network as well, as to a server on the same machine.
    pub const fn answers_offline(mut self) -> Self {
        self.needs_network = false;
        self
    }

    /// Has a run outlive the application: it is written down before it is sent, and sent by the next one if this ends before the server answers, as the same [`RunId`]. So the server has to recognize a run it was handed before, or the write come to the same done twice.
    ///
    /// It is sent until it is answered: one that [may be answered later](crate::Retry) is tried again for as long as it takes, whatever [`retries`](Self::retries) says. One the server refuses is told of as any other, and kept among [those refused](RemoteCache::refused_runs) until somebody runs it again or lets go of it. An application says as it starts what it [resumes](RemoteCache::resume).
    #[cfg(feature = "storage")]
    pub const fn outbox(mut self, outbox: Outbox<M>) -> Self {
        self.outbox = Some(outbox);
        self
    }
}

type Outcome<M> = Result<Rc<<M as Mutate>::Output>, <M as Mutate>::Error>;
type Settled<M> = Rc<dyn Fn(Outcome<M>)>;

/// What a component runs a write through, and reads where its runs stand from. Each is of its own: it tells of what was run through it and of nothing else.
pub struct Mutation<M: Mutate>(Kept<Handle<M>>);

pub(crate) struct Handle<M: Mutate> {
    cache: RemoteCache,
    surface: Option<SurfaceHandle>,
    owner: Option<OwnerId>,
    /// Those that have yet to end, in the order they were run.
    runs: RefCell<Vec<Rc<Run<M>>>>,
    pending: RwSignal<Vec<Rc<Run<M>>>>,
    activity: RwSignal<Activity>,
    outcome: RwSignal<Option<Outcome<M>>>,
    /// The last one run, whose outcome is the one to show.
    last: Cell<u64>,
    on_settled: RefCell<Vec<(Option<OwnerId>, Settled<M>)>>,
}

impl<M: Mutate> Clone for Mutation<M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M: Mutate> Copy for Mutation<M> {}

/// What runs a write of the type `M`, for as long as the component that made it is there. What it runs is the cache's: a write under way is seen through though its page is left.
///
/// ```
/// # use std::convert::Infallible;
/// # use telar_remote_core::{Changed, Mutate, RunId, mutation};
/// # #[derive(Clone)]
/// # struct RenameTodo { id: u32, title: String }
/// # impl Mutate for RenameTodo {
/// #     type Output = ();
/// #     type Error = Infallible;
/// #     async fn send(self, _: RunId) -> Result<(), Infallible> { Ok(()) }
/// #     fn changes(&self, _: Result<&(), &Infallible>, _: &mut Changed) {}
/// # }
/// let rename = mutation::<RenameTodo>();
/// rename.on_settled(|outcome| assert!(outcome.is_ok()));
/// rename.run(RenameTodo { id: 1, title: "Milk".to_owned() });
/// assert_eq!(rename.pending().len(), 1);
/// ```
pub fn mutation<M: Mutate>() -> Mutation<M> {
    let handle = Rc::new(Handle::<M> {
        cache: remote_cache(),
        surface: current_surface(),
        owner: owner_in_force(),
        runs: RefCell::default(),
        pending: signal(Vec::new()),
        activity: signal(Activity::Idle),
        outcome: signal(None),
        last: Cell::new(0),
        on_settled: RefCell::default(),
    });
    Mutation(Kept::shared(handle, |held| {
        held.downcast().expect("a mutation holds its handle")
    }))
}

impl<M: Mutate> Mutation<M> {
    #[track_caller]
    fn handle(&self) -> Rc<Handle<M>> {
        self.0.open(
            format_args!("mutation"),
            "used",
            "nothing of it, and call `mutation()` where it is needed",
        )
    }

    /// Sends `input`, after whatever goes before it in its [lane](Mutate::lane) and once there is a network. There is no taking it back: once sent, nobody can say whether the server applied it.
    #[track_caller]
    pub fn run(&self, input: M) {
        let at = Location::caller();
        let handle = self.handle();
        handle.cache.runs().start(input, Rc::downgrade(&handle), at);
    }

    /// What was run and has yet to end, in order, for a view that shows it as on its way. Follows it.
    #[track_caller]
    pub fn pending(&self) -> Vec<M> {
        let handle = self.handle();
        let read = |runs: &Vec<Rc<Run<M>>>| runs.iter().map(|run| run.input.clone()).collect();
        handle.pending.with(read)
    }

    /// How the last run ended, `None` until it does and while another is under way. Follows it.
    ///
    /// One that ends with no answer, because its future panicked or the cache was [cleared](RemoteCache::clear), leaves [`pending`](Self::pending) and no outcome.
    #[track_caller]
    pub fn outcome(&self) -> Option<Result<Rc<M::Output>, M::Error>> {
        self.handle().outcome.get()
    }

    /// What is being done about the last run that has yet to end: sent, tried again, or [`Waiting`](Activity::Waiting) for a network. One that waits behind another in its lane says what is done about that one. Follows it.
    #[track_caller]
    pub fn activity(&self) -> Activity {
        self.handle().activity.get()
    }

    /// Has `then` called with how each run of this handle ends, once everything it changed has been told. It goes with the component that registered it, so one that left is not acted for: a page is not opened over the one its reader went to.
    #[track_caller]
    pub fn on_settled(&self, then: impl Fn(Result<Rc<M::Output>, M::Error>) + 'static) {
        let handle = self.handle();
        let hook: (_, Settled<M>) = (owner_in_force(), Rc::new(then));
        handle.on_settled.borrow_mut().push(hook);
    }
}

impl<M: Mutate> Handle<M> {
    fn is_alive(&self) -> bool {
        self.owner.is_none_or(owner_is_alive)
    }

    pub(crate) fn began(&self, run: Rc<Run<M>>) {
        self.last.set(run.at);
        self.runs.borrow_mut().push(run);
        self.outcome.set(None);
        self.show_runs();
    }

    /// Takes out a run that ended, with no outcome if there was no answer.
    pub(crate) fn ended(&self, run: &Run<M>, outcome: Option<&Outcome<M>>) {
        self.runs.borrow_mut().retain(|other| other.at != run.at);
        if !self.is_alive() {
            return;
        }
        if let Some(outcome) = outcome.filter(|_| self.last.get() == run.at) {
            self.outcome.set(Some(outcome.clone()));
        }
        self.show_runs();
    }

    fn show_runs(&self) {
        self.pending.set(self.runs.borrow().clone());
        self.show_activity();
    }

    pub(crate) fn show_activity(&self) {
        if !self.is_alive() {
            return;
        }
        let last = self.runs.borrow().last().cloned();
        let activity = last.map_or(Activity::Idle, |run| run.shown_activity());
        self.activity.set_if_changed(activity);
    }

    /// Calls whoever asked to hear of it, each in the component it is of.
    pub(crate) fn tell(&self, outcome: &Outcome<M>) {
        self.on_settled
            .borrow_mut()
            .retain(|(owner, _)| owner.is_none_or(owner_is_alive));
        let hooks = self.on_settled.borrow().clone();
        for (owner, then) in hooks {
            if owner.is_none_or(owner_is_alive) {
                enter_surface_if_alive(self.surface, || {
                    with_owner(owner, || then(outcome.clone()));
                });
            }
        }
    }
}

/// What answers for `M` in place of its [`Mutate::send`], as [`RemoteCache::answer_mutation_with`] installs it.
pub(crate) type Sender<M> =
    Rc<dyn Fn(M, RunId) -> crate::LocalFuture<Result<<M as Mutate>::Output, <M as Mutate>::Error>>>;

pub(crate) fn sender_of<M: Mutate>(held: Option<Rc<dyn Any>>) -> Sender<M> {
    match held.and_then(|held| held.downcast_ref::<Sender<M>>().cloned()) {
        Some(sender) => sender,
        None => Rc::new(|input: M, run| Box::pin(input.send(run))),
    }
}

#[cfg(test)]
#[path = "mutation.test.rs"]
mod tests;
