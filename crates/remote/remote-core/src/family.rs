//! [`Family`]: every entry of one kind of resource, and what carries out the steps of each.

mod following;

use std::cell::{Cell, OnceCell, RefCell};
use std::future::Future;
use std::hash::Hash;
use std::panic::Location;
use std::rc::{Rc, Weak};
use std::time::Duration;

use lifecycle_core::{
    AppAttention, peek_app_attention, peek_app_returns, peek_connection, use_app_attention,
    use_app_returns, use_connection,
};
use reactive_core::{
    AnswerSender, AtDisposal, Moment, OwnerId, Pace, Paced, RwSignal, SurfaceHandle, Task, Timer,
    accepts_tasks, after_settle, answer, batch, dispose_owner, effect, enter_surface,
    owner_is_alive, owner_scope, run_after, signal, spawn_future, untrack, with_owner,
};
use rustc_hash::FxHashMap;

pub(crate) use following::Follow;
use following::Following;

use crate::life::{Event, Life, Next, Rules, Then};
use crate::pages::{Extent, Wants};
#[cfg(feature = "panels")]
use crate::told::{self, Resource, Standing};
use crate::told::{Teller, Try};
use crate::{Activity, Failure, LocalFuture, RemoteState};

type Answer<T, E> = LocalFuture<Result<T, E>>;

/// What asks for a key.
pub(crate) enum Source<K, T, E> {
    Whole(Rc<dyn Fn(K) -> Answer<T, E>>),
    /// For a list, over what is held of it.
    Pages(Rc<dyn Fn(K, Extent<T>) -> Answer<T, E>>),
}

impl<K, T, E> Clone for Source<K, T, E> {
    fn clone(&self) -> Self {
        match self {
            Self::Whole(ask) => Self::Whole(Rc::clone(ask)),
            Self::Pages(ask) => Self::Pages(Rc::clone(ask)),
        }
    }
}

impl<K, T, E> Source<K, T, E> {
    pub(crate) fn whole<F>(ask: impl Fn(K) -> F + 'static) -> Self
    where
        F: Future<Output = Result<T, E>> + 'static,
    {
        Self::Whole(Rc::new(move |key| Box::pin(ask(key))))
    }
}

/// Where a cache does its work: the surface whose clock and held work it follows, `None` for the ambient world, which no closing window ends, and the owner everything it makes goes with.
#[derive(Clone, Copy, PartialEq)]
pub struct Home {
    pub(crate) surface: Option<SurfaceHandle>,
    pub(crate) owner: OwnerId,
}

impl Home {
    /// That of the cache in force: see [`remote_cache`](crate::remote_cache).
    pub fn in_force() -> Self {
        crate::remote_cache().home()
    }

    /// One in the same place that ends with this one, or sooner by [`end`](Self::end).
    pub fn nested(self) -> Self {
        Self {
            surface: self.surface,
            owner: self.enter(|| owner_scope().id()),
        }
    }

    /// Ends what was made in it, its requests with the rest.
    pub fn end(self) {
        dispose_owner(self.owner);
    }

    /// Runs `f` there, following nothing it reads.
    pub fn enter<R>(self, f: impl FnOnce() -> R) -> R {
        enter_surface(self.surface, || with_owner(Some(self.owner), || untrack(f)))
    }

    /// Whether it has yet to end.
    pub fn is_alive(self) -> bool {
        owner_is_alive(self.owner)
    }
}

/// What the system says of the application, as far as it has something asked for again.
#[derive(Clone, Copy, PartialEq, Eq)]
struct World {
    returns: u64,
    is_hidden: bool,
    is_offline: bool,
}

impl World {
    fn peek() -> Self {
        Self {
            returns: peek_app_returns(),
            is_hidden: peek_app_attention() == AppAttention::Hidden,
            is_offline: !peek_connection().may_answer(),
        }
    }

    fn follow() -> Self {
        Self {
            returns: use_app_returns(),
            is_hidden: use_app_attention() == AppAttention::Hidden,
            is_offline: !use_connection().may_answer(),
        }
    }
}

/// Every entry of one kind of resource: how a key is fetched, when it is asked for again, and what is held of each.
pub struct Family<K: 'static, T: 'static, E: 'static>(Rc<Inner<K, T, E>>);

struct Inner<K: 'static, T: 'static, E: 'static> {
    home: Home,
    name: &'static str,
    source: RefCell<Source<K, T, E>>,
    /// What tells of a key by itself, `None` where nothing does.
    follow: RefCell<Option<Follow<K, T, E>>>,
    rules: Rules,
    teller: Teller<K>,
    lasting: Option<Rc<dyn Lasting<K, T>>>,
    entries: RefCell<FxHashMap<K, Rc<Entry<K, T, E>>>>,
    /// Whether nobody is asked for anything of it.
    is_silent: Cell<bool>,
    /// What is out of date and counts as fresh until the page it came in is left.
    of_page: RefCell<Vec<K>>,
    /// How many times everything was let go of.
    clears: RwSignal<u64>,
    world: Cell<World>,
    /// What comes by from time to time for the entries nobody follows any more: see [`Family::read`].
    round: RefCell<Option<Timer>>,
}

struct Entry<K: 'static, T: 'static, E: 'static> {
    key: K,
    /// What its signals and its request belong to, disposed as the entry is forgotten.
    owner: OwnerId,
    /// Who asked first of those that read it, which is what its requests say started them.
    asked_at: Cell<&'static Location<'static>>,
    state: RwSignal<RemoteState<Rc<T>, E>>,
    activity: RwSignal<Activity>,
    refresh_error: RwSignal<Option<E>>,
    life: Cell<Life>,
    /// What the server last said.
    data: RefCell<Option<Rc<T>>>,
    /// What is made to it before it is shown, in the order the writes were run.
    drafts: RefCell<Vec<Drafted<T>>>,
    /// The one with the other made to it.
    shown: RefCell<Option<Rc<T>>>,
    /// Why the last request came to nothing, until one does not.
    error: RefCell<Option<E>>,
    landed_at: Cell<Option<Moment>>,
    /// How old what landed was then: nothing, but for what another program had asked for.
    age_at_landing: Cell<Duration>,
    /// When a request last landed or came to nothing, which is what the next poll counts from.
    settled_at: Cell<Option<Moment>>,
    observers: Cell<usize>,
    following: Following<T>,
    /// Whether it is read through its state and not observed: see [`Family::read`].
    is_read: Cell<bool>,
    /// Whether anything ever followed its state.
    was_followed: Cell<bool>,
    /// Whether anything read its state without following it since it was last looked at.
    was_glanced_at: Cell<bool>,
    /// Whether what becomes of it once nobody observes it is waiting to be decided.
    is_leaving: Cell<bool>,
    is_prefetched: Cell<bool>,
    /// Whether what is asked for is only what is wanted at the ends of a list, and what is held of it is left as it is.
    is_extending: Cell<bool>,
    wants: OnceCell<Wants>,
    /// Leaves what it holds for another run of the application.
    leave: OnceCell<Paced<()>>,
    request: Cell<Option<Task>>,
    /// Which request is the one under way, so the end of one before it says nothing.
    turn: Cell<u64>,
    rest: RefCell<Option<Timer>>,
    poll: RefCell<Option<Timer>>,
    forgetting: RefCell<Option<Timer>>,
    loads: RefCell<Vec<Load<T, E>>>,
}

/// What an entry holds, apart from who reads it, to be written down.
pub(crate) struct Held<K, T> {
    pub(crate) key: K,
    pub(crate) data: Rc<T>,
    pub(crate) age: Duration,
    /// Whether it is to be asked for again whatever its age.
    pub(crate) is_outdated: bool,
}

/// Where what a family holds is found again by another run of the application.
pub(crate) trait Lasting<K, T> {
    /// What another run left of `key`.
    fn look_up(&self, key: &K) -> LocalFuture<Option<Held<K, T>>>;

    /// Leaves `held` for another run.
    fn keep(&self, held: Held<K, T>);

    /// Has what is left of the keys `chosen` picks be asked for again whatever its age.
    fn outdate(&self, chosen: Rc<dyn Fn(&K) -> bool>);

    /// Lets go of what is left of `key`.
    fn forget(&self, key: &K);

    /// Told as the family holds what it found here of `key`, and before it is shown.
    fn found(&self, key: &K);
}

/// How long passes between two times one entry is left for another run, however often it changes.
const LEFT_EVERY: Duration = Duration::from_secs(1);

/// What a write does to the data of an entry before the server has answered it.
pub(crate) struct Edit<T> {
    make: Rc<dyn Fn(&mut T)>,
    copy: fn(&T) -> T,
}

impl<T> Clone for Edit<T> {
    fn clone(&self) -> Self {
        Self {
            make: Rc::clone(&self.make),
            copy: self.copy,
        }
    }
}

impl<T: Clone> Edit<T> {
    pub(crate) fn new(make: impl Fn(&mut T) + 'static) -> Self {
        Self {
            make: Rc::new(make),
            copy: T::clone,
        }
    }
}

impl<T> Edit<T> {
    fn make_to(&self, data: &mut T) {
        (self.make)(data);
    }

    fn made_to(&self, data: &T) -> T {
        let mut copy = (self.copy)(data);
        self.make_to(&mut copy);
        copy
    }
}

struct Drafted<T> {
    run: u64,
    is_accepted: bool,
    edit: Edit<T>,
}

/// Code waiting for what the request answers. The outcome is put beside the sender and not through it, since it need not be `Send`.
struct Load<T, E> {
    outcome: Rc<RefCell<Option<Result<Rc<T>, E>>>>,
    settled: AnswerSender<()>,
}

impl<T, E> Load<T, E> {
    fn settle(self, outcome: Result<Rc<T>, E>) {
        self.outcome.replace(Some(outcome));
        self.settled.send(());
    }
}

impl<K, T, E> Clone for Family<K, T, E> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K, T, E> Family<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    /// A family that asks through `source`, called `name` where its requests are listed.
    pub fn new<F>(
        home: Home,
        name: &'static str,
        rules: Rules,
        source: impl Fn(K) -> F + 'static,
    ) -> Self
    where
        F: Future<Output = Result<T, E>> + 'static,
    {
        let source = Source::whole(source);
        Self::asking(home, name, rules, source, None, None, Teller::silent())
    }

    pub(crate) fn asking(
        home: Home,
        name: &'static str,
        rules: Rules,
        source: Source<K, T, E>,
        follow: Option<Follow<K, T, E>>,
        lasting: Option<Rc<dyn Lasting<K, T>>>,
        teller: Teller<K>,
    ) -> Self {
        let family = Rc::new(Inner {
            home,
            name,
            source: RefCell::new(source),
            follow: RefCell::new(follow),
            rules,
            teller,
            lasting,
            entries: RefCell::default(),
            is_silent: Cell::new(false),
            of_page: RefCell::default(),
            clears: home.enter(|| signal(0)),
            world: Cell::new(home.enter(World::peek)),
            round: RefCell::new(None),
        });
        let followed = Rc::downgrade(&family);
        home.enter(|| {
            effect(move || {
                let now = World::follow();
                if let Some(family) = followed.upgrade() {
                    untrack(|| family.hear(now));
                }
            });
        });
        Self(family)
    }

    /// Asks through `source` from the next request on, and follows nothing: what spoke for a key by itself spoke of what the source before this one answers.
    pub(crate) fn ask_through(&self, source: Source<K, T, E>) {
        let before = self.0.source.replace(source);
        drop(before);
        self.follow_through(None);
    }

    /// Asks nobody from now on, however it is told to: what is read of it goes on loading.
    pub(crate) fn silence(&self) {
        self.0.is_silent.set(true);
    }

    /// Follows every key through `follow` from now on, or none.
    pub(crate) fn follow_through(&self, follow: Option<Follow<K, T, E>>) {
        let before = self.0.follow.replace(follow);
        drop(before);
        for entry in self.0.all() {
            if self.0.follow_anew(&entry) {
                self.0.tell(&entry, Event::Invalidated);
            }
        }
    }

    /// Has the entry of `key` observed, and asked for if it is due, until what this answers is dropped.
    pub(crate) fn observe(&self, key: K, at: &'static Location<'static>) -> Observed<K, T, E> {
        let entry = self.0.entry(key, at);
        entry.observers.set(entry.observers.get() + 1);
        let is_old = self.0.is_old(&entry);
        self.0.tell(&entry, Event::Observed { is_old });
        Observed {
            family: self.clone(),
            entry,
            is_follower: false,
        }
    }

    /// [`observe`](Self::observe) that has the entry followed as well, from before it is asked for.
    pub(crate) fn follow(&self, key: K, at: &'static Location<'static>) -> Observed<K, T, E> {
        let entry = self.0.entry(key.clone(), at);
        entry.following.one_more();
        let is_new = self.0.follow(&entry);
        let mut observed = self.observe(key, at);
        observed.is_follower = true;
        let life = entry.life.get();
        if is_new && (life.is_looking() || !life.is_asking()) {
            self.0.tell(&entry, Event::Invalidated);
        }
        observed
    }

    /// Where `key` stands, following it, and asked for the first time it is read: for a caller that is handed a key each time and keeps nothing between two reads.
    ///
    /// The entry is observed for as long as something follows its state. Nothing says when that ends, so it is asked of the state where it matters: before a try is repeated, before anything is asked for again, by [`keeps_asking`](Self::keeps_asking), and from time to time to forget it. A read that follows nothing counts until the next of those.
    pub fn read(&self, key: K, at: &'static Location<'static>) -> RemoteState<Rc<T>, E> {
        let entry = self.0.entry(key, at);
        entry.is_read.set(true);
        let life = entry.life.get();
        let is_first = !life.is_observed() || life.asks_when_read();
        if is_first {
            self.0.tell(&entry, Event::Read);
        }
        let state = entry.state.get();
        if entry.state.has_subscribers() {
            entry.was_followed.set(true);
        } else if !is_first {
            entry.was_glanced_at.set(true);
        }
        self.0.go_round();
        state
    }

    /// Whether the request of `key` is still worth making, for a source that waited its turn. One that was followed by something and no longer is, is given up on.
    pub fn keeps_asking(&self, key: &K) -> bool {
        let Some(entry) = self.0.found(key) else {
            return false;
        };
        let is_over = entry.was_followed.get() && entry.is_left();
        if is_over {
            self.0.tell(&entry, Event::Released);
        }
        !is_over
    }

    /// Asks for `key` if it is due, and stays with it until it lands or comes to nothing.
    pub(crate) fn prefetch(&self, key: K, at: &'static Location<'static>) {
        let entry = self.0.entry(key, at);
        if !self.0.is_due(&entry) || entry.is_prefetched.replace(true) {
            return;
        }
        entry.observers.set(entry.observers.get() + 1);
        let is_old = self.0.is_old(&entry);
        self.0.tell(&entry, Event::Observed { is_old });
    }

    /// What is held of `key` if it is fresh, or what the request answers. The request starts here, not as the future is first polled.
    pub(crate) fn load(
        &self,
        key: K,
        at: &'static Location<'static>,
    ) -> impl Future<Output = Result<Rc<T>, E>> + use<K, T, E> {
        let observed = self.observe(key, at);
        let (settled, waiting) = answer();
        let load = Load {
            outcome: Rc::default(),
            settled,
        };
        let outcome = Rc::clone(&load.outcome);
        let fresh = observed.entry.shown.borrow().clone();
        match fresh.filter(|_| !self.0.is_due(&observed.entry)) {
            Some(data) => load.settle(Ok(data)),
            None => observed.entry.loads.borrow_mut().push(load),
        }
        async move {
            let _observed = observed;
            let _ = waiting.await;
            let outcome = outcome.take();
            outcome.expect("the request a load waits for ended without an answer")
        }
    }

    pub(crate) fn peek(&self, key: &K) -> Option<Rc<T>> {
        let entry = self.0.found(key)?;
        entry.shown.borrow().clone()
    }

    pub(crate) fn set(&self, key: K, data: T, at: &'static Location<'static>) {
        let entry = self.0.entry(key, at);
        entry.following.forget_heard();
        self.0.hold(&entry, Rc::new(data));
        self.0.leave(&entry);
        // Both count from what is written now.
        entry.forgetting.take();
        entry.poll.take();
        self.0.tell(&entry, Event::Given);
    }

    /// Says that what is held of `key` may no longer be true.
    pub fn invalidate(&self, key: &K) {
        if let Some(entry) = self.0.found(key) {
            self.0.look_at(&entry);
            self.0.tell(&entry, Event::Invalidated);
        }
        if self.0.lasting.is_some() {
            let key = key.clone();
            self.0.outdate_left(Rc::new(move |other| *other == key));
        }
    }

    pub(crate) fn invalidate_where(&self, chosen: impl Fn(&K) -> bool + 'static) {
        self.0.tell_each(|entry| {
            let is_chosen = chosen(&entry.key);
            is_chosen.then_some(Event::Invalidated)
        });
        self.0.outdate_left(Rc::new(chosen));
    }

    /// Shows what is held of the keys `chosen` picks with `edit` made to it, until [`settle_draft`](Self::settle_draft) says how `run` ended. They are not asked for meanwhile.
    pub(crate) fn draft(&self, chosen: &dyn Fn(&K) -> bool, run: u64, edit: &Edit<T>) {
        for entry in self.0.all() {
            if !chosen(&entry.key) || entry.data.borrow().is_none() || !entry.add_draft(run, edit) {
                continue;
            }
            entry.make_drafts();
            self.0.tell(&entry, Event::Drafted);
            self.0.leave(&entry);
        }
    }

    /// Takes away what `run` edited if it was refused, and otherwise leaves it until what the server holds arrives. Either way the keys it chose are out of date.
    pub(crate) fn settle_draft(
        &self,
        chosen: &Rc<dyn Fn(&K) -> bool>,
        run: u64,
        is_accepted: bool,
    ) {
        for entry in self.0.all() {
            let is_drafted = entry.drafts.borrow().iter().any(|draft| draft.run == run);
            if is_drafted {
                entry.drafts.borrow_mut().retain_mut(|draft| {
                    draft.is_accepted |= draft.run == run;
                    is_accepted || draft.run != run
                });
                entry.make_drafts();
            }
            if is_drafted || chosen(&entry.key) {
                self.0.tell(&entry, Event::Invalidated);
            }
        }
        self.0.outdate_left(Rc::clone(chosen));
    }

    /// Asks for what was edited and no write under way edits any more.
    pub(crate) fn resume(&self) {
        for entry in self.0.all() {
            let is_edited = entry.drafts.borrow().iter().any(|draft| !draft.is_accepted);
            if entry.life.get().is_drafted() && !is_edited {
                self.0.tell(&entry, Event::Undrafted);
            }
        }
    }

    /// How every entry stands, the data of each as `json` writes it.
    #[cfg(feature = "panels")]
    pub(crate) fn told(&self, json: Option<Rc<dyn Fn(&T) -> Option<String>>>) -> Vec<Resource> {
        let all = self.0.all().into_iter();
        all.map(|entry| self.0.told(entry, json.clone())).collect()
    }

    /// Everything the server said that is still held.
    pub(crate) fn held(&self) -> Vec<Held<K, T>> {
        let held = self
            .0
            .all()
            .into_iter()
            .filter_map(|entry| self.0.held(&entry));
        held.collect()
    }

    /// Holds what another program did, unless something of the same key arrived here. What came in a page counts as fresh until [`leave_page`](Self::leave_page).
    pub(crate) fn take_up(&self, held: Held<K, T>, is_of_page: bool) {
        let entry = self.0.entry(held.key, Location::caller());
        if entry.data.borrow().is_some() {
            return;
        }
        self.0.hold(&entry, held.data);
        entry.age_at_landing.set(held.age);
        self.0.tell(&entry, Event::Given);
        if !(held.is_outdated || self.0.is_old(&entry)) {
            return;
        }
        match is_of_page {
            true => self.0.of_page.borrow_mut().push(entry.key.clone()),
            false => self.0.tell(&entry, Event::Invalidated),
        }
    }

    /// Has what came in a page be asked for again.
    pub(crate) fn leave_page(&self) {
        for key in self.0.of_page.take() {
            if let Some(entry) = self.0.found(&key) {
                self.0.tell(&entry, Event::Invalidated);
            }
        }
    }

    /// Where each key something reads stands.
    pub(crate) fn read_states(&self) -> Vec<(K, Activity, RemoteState<Rc<T>, E>)> {
        let all = self.0.all().into_iter();
        all.filter(|entry| entry.life.get().is_observed())
            .map(|entry| {
                let (activity, state) = (entry.activity.peek(), entry.state.peek());
                (entry.key.clone(), activity, state)
            })
            .collect()
    }

    pub(crate) fn clear(&self) {
        batch(|| {
            self.0.clears.update(|clears| *clears += 1);
            for entry in self.0.all() {
                self.0.follow_anew(&entry);
            }
            self.0.tell_each(|entry| Some(entry.empty()));
        });
    }

    /// How many times everything was let go of, for who holds data of its own accord.
    pub(crate) fn clears(&self) -> RwSignal<u64> {
        self.0.clears
    }

    /// Lets go of what is held of `key`, which is asked for again if something reads it.
    pub(crate) fn clear_one(&self, key: &K) {
        if let Some(entry) = self.0.found(key) {
            self.0.look_at(&entry);
            self.0.follow_anew(&entry);
            self.0.tell(&entry, entry.empty());
        }
        if let Some(lasting) = &self.0.lasting {
            lasting.forget(key);
        }
    }
}

impl<K, T, E> Inner<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn found(&self, key: &K) -> Option<Rc<Entry<K, T, E>>> {
        self.entries.borrow().get(key).cloned()
    }

    fn all(&self) -> Vec<Rc<Entry<K, T, E>>> {
        self.entries.borrow().values().cloned().collect()
    }

    /// The entry of `key`, made with nothing in it the first time.
    fn entry(&self, key: K, asked_at: &'static Location<'static>) -> Rc<Entry<K, T, E>> {
        if let Some(entry) = self.found(&key) {
            if !entry.life.get().is_observed() {
                entry.asked_at.set(asked_at);
            }
            return entry;
        }
        let world = self.world.get();
        let is_offline = self.rules.needs_network && world.is_offline;
        let entry = self.home.enter(|| {
            let scope = owner_scope();
            Rc::new(Entry {
                key: key.clone(),
                owner: scope.id(),
                asked_at: Cell::new(asked_at),
                state: signal(RemoteState::Loading),
                activity: signal(Activity::Idle),
                refresh_error: signal(None),
                life: Cell::new(Life::new(
                    is_offline,
                    world.is_hidden,
                    self.lasting.is_some(),
                )),
                data: RefCell::new(None),
                drafts: RefCell::default(),
                shown: RefCell::new(None),
                error: RefCell::new(None),
                landed_at: Cell::new(None),
                age_at_landing: Cell::default(),
                settled_at: Cell::new(None),
                observers: Cell::new(0),
                following: Following::new(is_offline),
                is_read: Cell::new(false),
                was_followed: Cell::new(false),
                was_glanced_at: Cell::new(false),
                is_leaving: Cell::new(false),
                is_prefetched: Cell::new(false),
                is_extending: Cell::new(false),
                wants: OnceCell::new(),
                leave: OnceCell::new(),
                request: Cell::new(None),
                turn: Cell::new(0),
                rest: RefCell::new(None),
                poll: RefCell::new(None),
                forgetting: RefCell::new(None),
                loads: RefCell::default(),
            })
        });
        self.entries.borrow_mut().insert(key, Rc::clone(&entry));
        entry
    }

    fn is_old(&self, entry: &Entry<K, T, E>) -> bool {
        let Some(fresh_for) = self.rules.fresh_for else {
            return false;
        };
        self.age(entry).is_some_and(|age| age >= fresh_for)
    }

    /// How old the data is, `None` where there is none.
    fn age(&self, entry: &Entry<K, T, E>) -> Option<Duration> {
        let landed_at = entry.landed_at.get()?;
        let since = self.home.enter(|| landed_at.elapsed());
        Some(entry.age_at_landing.get().saturating_add(since))
    }

    /// What the server said that `entry` holds, `None` where it said nothing yet.
    fn held(&self, entry: &Entry<K, T, E>) -> Option<Held<K, T>> {
        let life = entry.life.get();
        Some(Held {
            key: entry.key.clone(),
            data: entry.data.borrow().clone()?,
            age: self.age(entry)?,
            is_outdated: life.is_due(false) || life.is_drafted(),
        })
    }

    #[cfg(feature = "panels")]
    fn told(
        self: &Rc<Self>,
        entry: Rc<Entry<K, T, E>>,
        json: Option<Rc<dyn Fn(&T) -> Option<String>>>,
    ) -> Resource {
        let life = entry.life.get();
        let is_held = entry.shown.borrow().is_some();
        let does = |event: fn() -> Event| -> Rc<dyn Fn()> {
            let (family, entry) = (Rc::downgrade(self), Rc::downgrade(&entry));
            Rc::new(move || {
                if let (Some(family), Some(entry)) = (family.upgrade(), entry.upgrade()) {
                    family.tell(&entry, event());
                }
            })
        };
        let forget = {
            let (family, key) = (Family(Rc::clone(self)), entry.key.clone());
            move || family.clear_one(&key)
        };
        let held = {
            let entry = Rc::clone(&entry);
            move || match (&*entry.shown.borrow(), &json) {
                (None, _) => told::Held::Nothing,
                (Some(data), Some(json)) => json(data).map_or(told::Held::Untold, told::Held::Json),
                (Some(_), None) => told::Held::Untold,
            }
        };
        let reads_its_state = entry.is_read.get() && entry.state.has_subscribers();
        Resource {
            name: (self.teller.name)(&entry.key),
            standing: match is_held {
                true if self.is_due(&entry) => Standing::Stale,
                true => Standing::Fresh,
                false if life.has_failed() => Standing::Failed,
                false => Standing::Loading,
            },
            activity: life.activity(),
            age: self.age(&entry),
            readers: entry.observers.get() + usize::from(reads_its_state),
            edits: entry.drafts.borrow().len(),
            error: entry
                .error
                .borrow()
                .as_ref()
                .map(|error| format!("{error:?}")),
            asked_at: entry.asked_at.get(),
            held: Rc::new(held),
            refresh: does(|| Event::Refreshed),
            invalidate: does(|| Event::Invalidated),
            forget: Rc::new(forget),
        }
    }

    /// Leaves what `entry` holds for another run of the application, now and then while it goes on changing.
    fn leave(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        if self.lasting.is_none() {
            return;
        }
        let make = || {
            let (family, entry) = (Rc::downgrade(self), Rc::downgrade(entry));
            let leave = move |()| {
                if let (Some(family), Some(entry)) = (family.upgrade(), entry.upgrade())
                    && let (Some(lasting), Some(held)) = (&family.lasting, family.held(&entry))
                {
                    lasting.keep(held);
                }
            };
            self.home
                .enter(|| Pace::throttle(LEFT_EVERY).run(AtDisposal::Run, leave))
        };
        with_owner(Some(entry.owner), || entry.leave.get_or_init(make).call(()));
    }

    /// Has what is left of the keys `chosen` picks be out of date for another run too.
    fn outdate_left(self: &Rc<Self>, chosen: Rc<dyn Fn(&K) -> bool>) {
        if let Some(lasting) = &self.lasting {
            lasting.outdate(chosen);
        }
    }

    /// Looks for what another run of the application left of `entry`.
    fn look_up(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        let lasting = self.lasting.as_ref();
        let found = lasting
            .expect("only what lasts is looked for")
            .look_up(&entry.key);
        let mut search = LookUp {
            family: Rc::downgrade(self),
            entry: Rc::downgrade(entry),
            is_over: false,
        };
        with_owner(Some(entry.owner), || {
            spawn_future(found, move |found| search.end(found)).named(self.name)
        });
    }

    /// Takes in what was found of `entry`, unless it arrived some other way meanwhile.
    fn take_found(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, found: Option<Held<K, T>>) {
        if !entry.life.get().is_looking() {
            return;
        }
        batch(|| {
            let is_old = found.map(|found| {
                self.hold(entry, found.data);
                entry.age_at_landing.set(found.age);
                if let Some(lasting) = &self.lasting {
                    lasting.found(&entry.key);
                }
                found.is_outdated || self.is_old(entry)
            });
            self.tell(entry, Event::Looked { is_old });
        });
    }

    fn is_due(&self, entry: &Entry<K, T, E>) -> bool {
        entry.life.get().is_due(self.is_old(entry))
    }

    fn hear(self: &Rc<Self>, now: World) {
        let before = self.world.replace(now);
        if now == before {
            return;
        }
        if now.is_offline != before.is_offline && self.rules.needs_network {
            for entry in self.all() {
                match now.is_offline {
                    true => entry.following.go_offline(),
                    false => self.follow_online(&entry),
                }
            }
            self.tell_each(|entry| {
                Some(match now.is_offline {
                    true => Event::Disconnected,
                    false => Event::Connected {
                        is_old: self.is_old(entry),
                    },
                })
            });
        }
        if now.is_hidden != before.is_hidden {
            let event = match now.is_hidden {
                true => Event::Hidden,
                false => Event::Shown,
            };
            self.tell_each(|_| Some(event));
        }
        if now.returns != before.returns {
            self.tell_each(|entry| {
                Some(Event::Returned {
                    is_old: self.is_old(entry),
                })
            });
        }
    }

    /// Tells every entry what `event` answers for it, over a copy of the list, since a step may add an entry or take one out.
    fn tell_each(self: &Rc<Self>, event: impl Fn(&Entry<K, T, E>) -> Option<Event>) {
        let entries = self.all();
        batch(|| {
            for entry in entries {
                self.look_at(&entry);
                if let Some(event) = event(&entry) {
                    self.tell(&entry, event);
                }
            }
        });
    }

    /// Lets go of an entry that is not being asked for if nothing follows it any more.
    fn look_at(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        let life = entry.life.get();
        if life.is_observed() && !life.is_asking() && entry.is_left() {
            self.tell(entry, Event::Released);
        }
    }

    /// Comes by after a while to let go of what nothing follows, and again for as long as anything is.
    fn go_round(self: &Rc<Self>) {
        if self.round.borrow().as_ref().is_some_and(Timer::is_pending) {
            return;
        }
        let family = Rc::downgrade(self);
        let round = move || {
            if let Some(family) = family.upgrade() {
                family.come_by();
            }
        };
        let timer = self.home.enter(|| run_after(self.rules.unused_for, round));
        self.round.replace(Some(timer));
    }

    fn come_by(self: &Rc<Self>) {
        self.tell_each(|entry| {
            entry.was_glanced_at.set(false);
            None
        });
        let is_any_read = {
            let entries = self.entries.borrow();
            entries
                .values()
                .any(|entry| entry.life.get().is_observed() && entry.is_read.get())
        };
        if is_any_read {
            self.go_round();
        }
    }

    fn tell(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, event: Event) {
        // An observer may let go of its entry once the surface the cache was of is gone, with everything in it.
        if !self.home.is_alive() || !owner_is_alive(entry.owner) {
            return;
        }
        let mut life = entry.life.get();
        let event = match event {
            // It asks for what is held, which the request on its way does not.
            Event::Refreshed if entry.is_extending.get() => Event::Invalidated,
            event => event,
        };
        if asks_for_what_is_held(event, life) {
            entry.is_extending.set(false);
        }
        let next = life.step(event, &self.rules);
        entry.life.set(life);
        self.home
            .enter(|| batch(|| self.carry_out(entry, life, next)));
    }

    /// Asks for what is wanted at the ends of what is held of `entry`, with whatever else is being asked for of it.
    fn extend(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        let life = entry.life.get();
        if !life.is_asking() {
            let is_whole = life.is_due(false) && !entry.is_extending.get();
            entry.is_extending.set(!is_whole);
        }
        self.tell(entry, Event::Extended);
    }

    fn carry_out(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, life: Life, next: Next) {
        let given_up = next.gives_up.then(|| entry.end_request()).flatten();
        match next.then {
            Some(Then::LookUp) => self.look_up(entry),
            Some(Then::Start) => self.start(entry),
            Some(Then::Rest(time)) => {
                let (family, rested) = (Rc::downgrade(self), Rc::downgrade(entry));
                let over = move || {
                    if let (Some(family), Some(entry)) = (family.upgrade(), rested.upgrade()) {
                        let event = match entry.is_left() {
                            true => Event::Released,
                            false => Event::RestOver,
                        };
                        family.tell(&entry, event);
                    }
                };
                entry.rest.replace(Some(run_after(time, over)));
            }
            Some(Then::Forget) => self.forget(entry),
            None => {}
        }
        if next.then != Some(Then::Forget) {
            self.set_timers(entry, life);
            entry.show(life);
            if !(life.is_asking() || life.has_failed() || life.is_drafted()) {
                entry.is_extending.set(false);
                entry.wants.get().inspect(|wants| wants.lower());
            }
        }
        if !life.is_asking() && entry.is_prefetched.take() {
            self.let_go(entry);
        }
        // Last, since what the future held may ask the cache for something as it is dropped.
        if let Some(request) = given_up {
            request.cancel();
        }
    }

    /// Tells `entry` of `event` later, if both are still there.
    fn on_entry(
        self: &Rc<Self>,
        entry: &Rc<Entry<K, T, E>>,
        event: Event,
    ) -> impl FnOnce() + use<K, T, E> {
        let (family, entry) = (Rc::downgrade(self), Rc::downgrade(entry));
        move || {
            if let (Some(family), Some(entry)) = (family.upgrade(), entry.upgrade()) {
                family.tell(&entry, event);
            }
        }
    }

    fn start(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        entry.rest.take();
        entry.was_glanced_at.set(false);
        entry.turn.set(entry.turn.get() + 1);
        let request = Request {
            family: Rc::downgrade(self),
            entry: Rc::downgrade(entry),
            turn: entry.turn.get(),
            told: Some(self.teller.begin("Load", &entry.key)),
        };
        let (family, asker) = (Rc::clone(self), Rc::clone(entry));
        // The source is read as the future is first polled, so one installed in the turn that asked is the one that answers.
        let asked = async move {
            if family.is_silent.get() {
                drop((family, asker));
                return std::future::pending().await;
            }
            let source = family.source.borrow().clone();
            let key = asker.key.clone();
            let answer = match source {
                Source::Whole(ask) => ask(key),
                Source::Pages(ask) => ask(key, asker.extent()),
            };
            drop((family, asker));
            answer.await
        };
        let task = with_owner(Some(entry.owner), || {
            spawn_future(asked, move |outcome| request.answer(outcome))
        });
        entry.request.set(Some(
            task.named(self.name).with_origin(entry.asked_at.get()),
        ));
    }

    fn settle(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, outcome: Result<T, E>) {
        entry.request.take();
        match outcome {
            Ok(mut data) => {
                entry.following.make_heard(&mut data);
                let landed = (entry.landed_at.get(), entry.age_at_landing.get());
                self.hold(entry, Rc::new(data));
                if entry.is_extending.get() {
                    entry.landed_at.set(landed.0);
                    entry.age_at_landing.set(landed.1);
                }
                self.tell(entry, Event::Landed);
                self.leave(entry);
            }
            Err(error) => {
                let mut life = entry.life.get();
                let next = life.step(Event::Failed(error.retry()), &self.rules);
                entry.life.set(life);
                if !life.is_asking() {
                    if entry.drafts.borrow().is_empty() {
                        entry.following.forget_heard();
                    }
                    self.count_from_now(entry);
                    entry.error.replace(Some(error));
                }
                self.home
                    .enter(|| batch(|| self.carry_out(entry, life, next)));
            }
        }
    }

    /// Puts `data` in the entry as of now.
    fn hold(&self, entry: &Entry<K, T, E>, data: Rc<T>) {
        // What the server says now holds what it accepted before.
        entry.drafts.borrow_mut().retain(|draft| !draft.is_accepted);
        entry.put(data);
        entry.error.take();
        self.count_from_now(entry);
        entry.landed_at.set(entry.settled_at.get());
        entry.age_at_landing.take();
    }

    fn count_from_now(&self, entry: &Entry<K, T, E>) {
        entry.settled_at.set(Some(self.home.enter(Moment::now)));
    }

    /// Starts and stops what the clock does to the entry by where it stands.
    fn set_timers(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, life: Life) {
        if let Some(rest) = &*entry.rest.borrow() {
            match life.rest_is_paused() {
                true => rest.pause(),
                false => rest.resume(),
            }
        }
        let every = self.rules.every.filter(|_| life.polls(&self.rules));
        set_timer(&entry.poll, every, |every| {
            let passed = entry.settled_at.get().map(|at| at.elapsed());
            let left = every.saturating_sub(passed.unwrap_or_default());
            run_after(left, self.on_entry(entry, Event::PollDue))
        });
        let unused_for = life.is_unused().then_some(self.rules.unused_for);
        set_timer(&entry.forgetting, unused_for, |time| {
            run_after(time, self.on_entry(entry, Event::Unused))
        });
    }

    /// One less observer. What becomes of the entry with none is decided once every write so far has reached its effects, so a view built again in the same turn neither gives up on the request nor sends another.
    fn let_go(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        entry.observers.set(entry.observers.get() - 1);
        let is_followed_for_nobody =
            |entry: &Entry<K, T, E>| !entry.following.is_wanted() && entry.following.is_under_way();
        let is_over = entry.observers.get() == 0 || is_followed_for_nobody(entry);
        if !is_over || entry.is_leaving.replace(true) {
            return;
        }
        let (family, entry) = (Rc::clone(self), Rc::clone(entry));
        // Queued in the cache's own surface: the one the observer was in may be going, and what waits in it with it.
        enter_surface(self.home.surface, || {
            after_settle(move || {
                entry.is_leaving.set(false);
                if is_followed_for_nobody(&entry) {
                    entry.following.stop();
                }
                if entry.observers.get() == 0 {
                    family.tell(&entry, Event::Released);
                }
            });
        });
    }

    fn forget(&self, entry: &Rc<Entry<K, T, E>>) {
        let forgotten = self.entries.borrow_mut().remove(&entry.key);
        entry.rest.take();
        entry.poll.take();
        entry.forgetting.take();
        dispose_owner(entry.owner);
        drop(forgotten);
    }
}

/// Whether `event` leaves an entry that stands at `life` with what it holds to be asked for, and not only what is wanted beside it.
fn asks_for_what_is_held(event: Event, life: Life) -> bool {
    match event {
        Event::Refreshed | Event::Invalidated | Event::PollDue | Event::Cleared => true,
        Event::Observed { is_old } | Event::Returned { is_old } | Event::Connected { is_old } => {
            is_old && !life.is_running()
        }
        _ => false,
    }
}

/// Starts the timer in `slot` if `time` says how long and there is none, or stops the one there is.
fn set_timer(
    slot: &RefCell<Option<Timer>>,
    time: Option<Duration>,
    start: impl FnOnce(Duration) -> Timer,
) {
    let waits = slot.borrow().as_ref().is_some_and(Timer::is_pending);
    let timer = match time {
        Some(_) if waits => return,
        Some(time) => Some(start(time)),
        None => None,
    };
    let before = slot.replace(timer);
    drop(before);
}

impl<K, T, E: Failure> Entry<K, T, E> {
    fn wants(&self) -> Wants {
        let make = || with_owner(Some(self.owner), Wants::none);
        *self.wants.get_or_init(make)
    }

    /// What a request for a list starts from.
    fn extent(&self) -> Extent<T> {
        let wants = self.wants();
        Extent {
            held: self.data.borrow().clone(),
            is_extension: self.is_extending.get() && wants.is_any(),
            wants,
        }
    }

    /// Whether it was read through its state and nothing reads that any more.
    fn is_left(&self) -> bool {
        self.is_read.get()
            && self.observers.get() == 0
            && !self.was_glanced_at.get()
            && !self.state.has_subscribers()
    }

    /// Has `edit` made by `run`, after those of the runs before it. Answers whether it was not already.
    fn add_draft(&self, run: u64, edit: &Edit<T>) -> bool {
        let mut drafts = self.drafts.borrow_mut();
        if drafts
            .iter()
            .any(|draft| Rc::ptr_eq(&draft.edit.make, &edit.make))
        {
            return false;
        }
        let at = drafts.partition_point(|draft| draft.run <= run);
        let edit = edit.clone();
        drafts.insert(
            at,
            Drafted {
                run,
                is_accepted: false,
                edit,
            },
        );
        true
    }

    /// Has `data` be what the server says, keeping what was there if it is equal.
    fn put(&self, data: Rc<T>)
    where
        T: PartialEq,
    {
        let held = self.data.borrow().clone();
        if held.is_none_or(|held| held != data) {
            let before = self.data.replace(Some(data));
            drop(before);
        }
        self.make_drafts();
    }

    /// Works out what to show, keeping what is shown if it comes to the same.
    fn make_drafts(&self)
    where
        T: PartialEq,
    {
        let data = self.data.borrow().clone();
        let edits: Vec<_> = {
            let drafts = self.drafts.borrow();
            drafts.iter().map(|draft| draft.edit.clone()).collect()
        };
        let shown = match (data, edits.first()) {
            (Some(data), Some(first)) => {
                let mut copy = (first.copy)(&data);
                for edit in &edits {
                    (edit.make)(&mut copy);
                }
                Some(Rc::new(copy))
            }
            (data, _) => data,
        };
        let is_same = match (&*self.shown.borrow(), &shown) {
            (Some(before), Some(now)) => Rc::ptr_eq(before, now) || before == now,
            (before, now) => before.is_none() && now.is_none(),
        };
        if !is_same {
            let before = self.shown.replace(shown);
            drop(before);
        }
    }

    /// Takes out all there is to show. Answers what to tell the entry of then.
    fn empty(&self) -> Event {
        let held = (self.data.take(), self.shown.take(), self.drafts.take());
        self.error.take();
        self.wants.get().inspect(|wants| wants.lower());
        self.landed_at.set(None);
        self.settled_at.set(None);
        drop(held);
        Event::Cleared
    }

    /// Takes out the request under way, or ends the rest before the next one.
    fn end_request(&self) -> Option<Task> {
        self.rest.take();
        self.turn.set(self.turn.get() + 1);
        self.request.take()
    }

    /// Puts where the entry stands in the signals that are read, each only if it changed.
    fn show(&self, life: Life) {
        let data = self.shown.borrow().clone();
        let error = self.error.borrow().clone();
        self.refresh_error
            .set_if_changed(error.clone().filter(|_| data.is_some()));
        self.activity.set_if_changed(life.activity());
        self.state.set_if_changed(match (data, error) {
            (Some(data), _) => RemoteState::Ready(data),
            (None, Some(error)) if !life.is_asking() => RemoteState::Failed(error),
            (None, _) => RemoteState::Loading,
        });
        if life.is_unsettled() {
            return;
        }
        let loads = self.loads.take();
        if loads.is_empty() {
            return;
        }
        let outcome = match (self.error.borrow().clone(), self.shown.borrow().clone()) {
            (Some(error), _) => Some(Err(error)),
            (None, data) => data.map(Ok),
        };
        for (load, outcome) in loads.into_iter().zip(std::iter::repeat(outcome)) {
            if let Some(outcome) = outcome {
                load.settle(outcome);
            }
        }
    }
}

/// An entry and the family it is of.
type Asked<K, T, E> = (Rc<Inner<K, T, E>>, Rc<Entry<K, T, E>>);

/// One request, held by what hears its answer: it is dropped however the request ends, and says so when that was without an answer.
struct Request<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    family: Weak<Inner<K, T, E>>,
    entry: Weak<Entry<K, T, E>>,
    turn: u64,
    told: Option<Try>,
}

impl<K, T, E> Request<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    /// The entry it is still the request of, once.
    fn take_entry(&self) -> Option<Asked<K, T, E>> {
        let (family, entry) = (self.family.upgrade()?, self.entry.upgrade()?);
        if entry.turn.get() != self.turn {
            return None;
        }
        entry.turn.set(self.turn + 1);
        Some((family, entry))
    }

    fn answer(mut self, outcome: Result<T, E>) {
        if let Some(told) = self.told.take() {
            told.end(outcome.is_ok());
        }
        if let Some((family, entry)) = self.take_entry() {
            family.settle(&entry, outcome);
        }
    }
}

impl<K, T, E> Drop for Request<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn drop(&mut self) {
        // Everything is being ended, and the cache with the rest.
        if !accepts_tasks() {
            return;
        }
        if let Some((family, entry)) = self.take_entry() {
            entry.request.take();
            family.count_from_now(&entry);
            let unanswered = entry.loads.take();
            drop(unanswered);
            family.tell(&entry, Event::Broke);
        }
    }
}

/// Looking for what another run left of an entry, held by what hears how it ends: it is dropped however that comes, and says so when nothing was answered.
struct LookUp<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    family: Weak<Inner<K, T, E>>,
    entry: Weak<Entry<K, T, E>>,
    is_over: bool,
}

impl<K, T, E> LookUp<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn end(&mut self, found: Option<Held<K, T>>) {
        if !std::mem::replace(&mut self.is_over, true)
            && let (Some(family), Some(entry)) = (self.family.upgrade(), self.entry.upgrade())
        {
            family.take_found(&entry, found);
        }
    }
}

impl<K, T, E> Drop for LookUp<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn drop(&mut self) {
        if accepts_tasks() {
            self.end(None);
        }
    }
}

/// An entry somebody reads, observed until this is dropped.
pub(crate) struct Observed<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    family: Family<K, T, E>,
    entry: Rc<Entry<K, T, E>>,
    is_follower: bool,
}

impl<K, T, E> Observed<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    pub(crate) fn state(&self) -> RwSignal<RemoteState<Rc<T>, E>> {
        self.entry.state
    }

    pub(crate) fn activity(&self) -> RwSignal<Activity> {
        self.entry.activity
    }

    pub(crate) fn refresh_error(&self) -> RwSignal<Option<E>> {
        self.entry.refresh_error
    }

    pub(crate) fn wants(&self) -> Wants {
        self.entry.wants()
    }

    /// Asks for more at the `end` of what is held, unless that is being asked for.
    pub(crate) fn extend(&self, end: impl FnOnce(Wants) -> RwSignal<bool>) {
        end(self.entry.wants()).set_if_changed(true);
        self.family.0.extend(&self.entry);
    }

    pub(crate) fn refresh(&self) {
        self.family.0.follow(&self.entry);
        self.family.0.tell(&self.entry, Event::Refreshed);
    }
}

/// Two are equal when they observe one entry.
impl<K, T, E> PartialEq for Observed<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.entry, &other.entry)
    }
}

impl<K, T, E> Drop for Observed<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn drop(&mut self) {
        if self.is_follower {
            self.entry.following.one_less();
        }
        self.family.0.let_go(&self.entry);
    }
}

#[cfg(test)]
#[path = "family.test.rs"]
mod tests;
