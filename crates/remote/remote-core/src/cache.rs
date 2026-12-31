//! [`RemoteCache`]: every resource a thread holds, or one surface apart from the rest, and which of them is read.

use std::any::{Any, TypeId, type_name};
use std::cell::{Cell, OnceCell, RefCell, RefMut};
use std::future::Future;
use std::marker::PhantomData;
use std::panic::Location;
use std::rc::Rc;

use reactive_core::{
    Kept, current_surface, detached, enter_surface, in_surface_world, owner_scope, root_scope,
    with_owner,
};
use rustc_hash::FxHashMap;

use crate::family::{Family, Follow, Home, Lasting, Source};
use crate::keep::{Shelf, Shelves};
#[cfg(feature = "storage")]
use crate::lasting::{Left, Records};
use crate::mutation::Sender;
use crate::page::{self, PageRequests};
use crate::pages::gather;
use crate::runs::Runs;
#[cfg(feature = "panels")]
use crate::told;
use crate::told::{Teller, Witnessed};
use crate::{
    Activity, Feed, Fetch, FetchPages, Keep, LocalFuture, Mutate, Page, RemoteState, RunId,
};

type FamilyOf<K> = Family<K, <K as Fetch>::Data, <K as Fetch>::Error>;

trait AnyFamily {
    fn clear(&self);
    /// What it holds, by the name it is kept under, if it is.
    fn write_down(&self) -> Option<(&'static str, Shelf)>;
    /// [`write_down`](Self::write_down) for a page.
    fn write_page_down(&self) -> Option<(&'static str, Shelf)>;
    /// Takes what was written down under its name, if anything was.
    fn take_up(&self, kinds: &Kinds);
    fn leave_page(&self);
    /// Adds where what is read of it stands, if a page is to have it.
    fn tell_requests(&self, requests: &mut PageRequests);
    /// How each of its entries stands.
    #[cfg(feature = "panels")]
    fn told(&self) -> Vec<told::Resource>;
    fn as_any(&self) -> &dyn Any;
}

impl<K: Fetch> AnyFamily for Kind<K> {
    fn clear(&self) {
        self.family.clear();
    }

    fn write_down(&self) -> Option<(&'static str, Shelf)> {
        let keep = self.keep?;
        Some((keep.name, keep.write_down(self.family.held())))
    }

    fn write_page_down(&self) -> Option<(&'static str, Shelf)> {
        self.keep.filter(|keep| keep.is_in_pages)?;
        let (name, mut shelf) = self.write_down()?;
        shelf.outdate();
        Some((name, shelf))
    }

    fn leave_page(&self) {
        self.family.leave_page();
    }

    fn tell_requests(&self, requests: &mut PageRequests) {
        let Some(keep) = self.keep.filter(|keep| keep.is_in_pages) else {
            return;
        };
        for (key, activity, state) in self.family.read_states() {
            let named = || {
                let key = (keep.write_key)(&key).unwrap_or_default();
                format!("`{}` {key}", keep.name)
            };
            match state {
                RemoteState::Failed(error) => {
                    requests.failed.push(format!("{}: {error:?}", named()));
                }
                _ if activity != Activity::Idle => requests.waiting.push(named()),
                _ => {}
            }
        }
    }

    fn take_up(&self, kinds: &Kinds) {
        let Some(keep) = self.keep else {
            return;
        };
        let shelf = kinds.shelves(keep.read_shelves).remove(keep.name);
        if let Some(shelf) = shelf {
            for held in keep.read_back(shelf) {
                self.family.take_up(held, kinds.is_of_page.get());
            }
        }
    }

    #[cfg(feature = "panels")]
    fn told(&self) -> Vec<told::Resource> {
        let json = self.keep.map(|keep| {
            let write = move |data: &K::Data| (keep.write_data)(data).ok();
            Rc::new(write) as Rc<dyn Fn(&K::Data) -> Option<String>>
        });
        self.family.told(json)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The family of one [`Fetch`] type.
struct Kind<K: Fetch> {
    family: FamilyOf<K>,
    keep: Option<Keep<K>>,
}

struct Kinds {
    home: Home,
    /// What it leaves for another run of the application, and finds of the last.
    #[cfg(feature = "storage")]
    records: Rc<Records>,
    leaves: Leaves,
    witnessed: Witnessed,
    by_type: RefCell<FxHashMap<TypeId, Rc<dyn AnyFamily>>>,
    /// The type kept under each name.
    names: RefCell<FxHashMap<&'static str, &'static str>>,
    /// What was written down by another program of the resources not used yet.
    to_take_up: RefCell<Shelves>,
    /// The same as it came. It is read for the first resource that is kept, so an application with none links nothing that would.
    unread: RefCell<Option<String>>,
    /// Whether that came in a page that has yet to be left.
    is_of_page: Cell<bool>,
    /// The writes under way, made as the first is run.
    runs: OnceCell<Rc<Runs>>,
}

impl Kinds {
    fn all(&self) -> Vec<Rc<dyn AnyFamily>> {
        self.by_type.borrow().values().cloned().collect()
    }

    fn take_up(&self, written: &str) {
        self.unread.replace(Some(written.to_owned()));
        for kind in self.all() {
            kind.take_up(self);
        }
    }

    /// What was written down and nobody took up yet, through `read` if it was not read.
    fn shelves(&self, read: fn(&str) -> Option<Shelves>) -> RefMut<'_, Shelves> {
        if let Some(shelves) = self.unread.take().and_then(|written| read(&written)) {
            self.to_take_up.replace(shelves);
        }
        self.to_take_up.borrow_mut()
    }
}

/// What the application holds of its remote data: one entry for each key asked for, shared by every window, so two that read the same share one request.
///
/// A `Copy` handle, which [`remote_cache`] answers. Reading a resource in a view takes none of this: that is [`remote`](crate::remote()). The cache is for what is said from outside one: that something changed on the server, that a page is about to be opened, that somebody signed out, or what to answer in a test.
///
/// ```
/// use telar_remote_core::{Fetch, remote_cache};
/// # use std::convert::Infallible;
/// #
/// #[derive(Clone, PartialEq, Eq, Hash)]
/// struct Todos {
///     page: u32,
/// }
/// #
/// # impl Fetch for Todos {
/// #     type Data = Vec<String>;
/// #     type Error = Infallible;
/// #
/// #     async fn fetch(self) -> Result<Vec<String>, Infallible> {
/// #         Ok(Vec::new())
/// #     }
/// # }
///
/// let cache = remote_cache();
/// cache.prefetch(Todos { page: 2 });
/// cache.set(Todos { page: 1 }, vec!["Milk".to_owned()]);
/// cache.invalidate(&Todos { page: 1 });
/// cache.invalidate_where(|todos: &Todos| todos.page > 3);
/// cache.invalidate_all::<Todos>();
/// ```
#[derive(Clone, Copy)]
pub struct RemoteCache(Kept<Kinds>);

impl RemoteCache {
    fn make(home: Home, leaves: Leaves) -> Self {
        let kinds = Rc::new(Kinds {
            home,
            leaves,
            witnessed: Witnessed::default(),
            #[cfg(feature = "storage")]
            records: Records::new(home, leaves),
            by_type: RefCell::default(),
            names: RefCell::default(),
            to_take_up: RefCell::default(),
            unread: RefCell::default(),
            is_of_page: Cell::new(false),
            runs: OnceCell::new(),
        });
        Self(with_owner(Some(home.owner), || {
            Kept::shared(kinds, |held| {
                held.downcast().expect("a cache holds its kinds")
            })
        }))
    }

    fn is_open(self) -> bool {
        self.0.get().is_some()
    }

    #[track_caller]
    fn kinds(self) -> Rc<Kinds> {
        self.0.open(
            format_args!("remote cache"),
            "used",
            "nothing of it, and call `remote_cache()` where it is needed",
        )
    }

    #[track_caller]
    pub(crate) fn home(self) -> Home {
        self.kinds().home
    }

    #[track_caller]
    pub(crate) fn runs(self) -> Rc<Runs> {
        let kinds = self.kinds();
        self.witness();
        Rc::clone(
            kinds
                .runs
                .get_or_init(|| Runs::new(self, kinds.home, kinds.leaves)),
        )
    }

    /// The entries of `K` if anything is known of one, here or in what another program wrote down.
    #[track_caller]
    pub(crate) fn found<K: Fetch>(self) -> Option<FamilyOf<K>> {
        let kinds = self.kinds();
        let made = kinds.by_type.borrow().get(&TypeId::of::<K>()).cloned();
        match made {
            Some(kind) => {
                let kind = kind.as_any().downcast_ref::<Kind<K>>()?;
                Some(kind.family.clone())
            }
            None => {
                let waits =
                    |keep: Keep<K>| kinds.shelves(keep.read_shelves).contains_key(keep.name);
                <K as Fetch>::policy()
                    .keep
                    .is_some_and(waits)
                    .then(|| self.make_family())
            }
        }
    }

    /// The entries of `K` if anything may be known of one, here, in what another program wrote down or in what another run left.
    #[track_caller]
    pub(crate) fn known<K: Fetch>(self) -> Option<FamilyOf<K>> {
        self.found::<K>().or_else(|| {
            let keep = <K as Fetch>::policy().keep;
            let is_left = keep.is_some_and(|keep| keep.across_runs.is_some());
            is_left.then(|| self.make_family())
        })
    }

    /// The entries of `K`, made with its policy the first time they are asked for.
    #[track_caller]
    pub(crate) fn family<K: Fetch>(self) -> FamilyOf<K> {
        self.found::<K>().unwrap_or_else(|| self.make_family())
    }

    #[cfg(feature = "storage")]
    /// Shows what the writes under way draft of `key`, which holds since they were run what was there before them.
    pub(crate) fn redraft<K: Fetch>(self, key: &K) {
        if let Some(kinds) = self.0.get()
            && let Some(runs) = kinds.runs.get()
        {
            runs.redraft(key);
        }
    }

    /// Has it have its witness, if whatever keeps panels makes one.
    fn witness(self) {
        #[cfg(feature = "panels")]
        self.kinds().witnessed.begin_with(self);
    }

    pub(crate) fn witnessed(self) -> Witnessed {
        self.kinds().witnessed.clone()
    }

    fn teller<K: Fetch>(self, keep: Option<Keep<K>>) -> Teller<K> {
        #[cfg(not(feature = "panels"))]
        let _ = keep;
        Teller {
            witnessed: self.witnessed(),
            #[cfg(feature = "panels")]
            name: Rc::new(move |key| {
                let written = keep.and_then(|keep| (keep.write_key)(key).ok());
                match written {
                    // A type with nothing in it, which is its own name.
                    Some(key) if key == "null" => told::short_name::<K>().to_owned(),
                    Some(key) => format!("{} {key}", told::short_name::<K>()),
                    None => told::spelled(key),
                }
            }),
            _of: PhantomData,
        }
    }

    /// What it holds and what it is sending, for a tool that shows it.
    #[cfg(feature = "panels")]
    pub fn told(self) -> told::Told {
        let kinds = self.kinds();
        let mut resources: Vec<_> = kinds.all().iter().flat_map(|kind| kind.told()).collect();
        resources.sort_by(|one, other| one.name.cmp(&other.name));
        told::Told {
            resources,
            writes: kinds.runs.get().map_or_else(Vec::new, |runs| runs.told()),
        }
    }

    #[cfg(feature = "storage")]
    fn lasting<K: Fetch>(self, keep: Option<Keep<K>>) -> Option<Rc<dyn Lasting<K, K::Data>>> {
        let left = Left::of(keep?, Rc::clone(&self.kinds().records), self)?;
        Some(Rc::new(left))
    }

    #[cfg(not(feature = "storage"))]
    fn lasting<K: Fetch>(self, _: Option<Keep<K>>) -> Option<Rc<dyn Lasting<K, K::Data>>> {
        None
    }

    #[track_caller]
    fn make_family<K: Fetch>(self) -> FamilyOf<K> {
        let kinds = self.kinds();
        self.witness();
        let (policy, name) = (K::policy(), type_name::<K>());
        if let Some(keep) = policy.keep {
            let other = kinds.names.borrow_mut().insert(keep.name, name);
            if let Some(other) = other {
                panic!(
                    "`{}` names both {other} and {name}: a resource is kept under a name of its own",
                    keep.name
                );
            }
        }
        let source = match policy.gather {
            Some(gather) => Source::Pages(Rc::new(move |key, extent| {
                gather(key, extent, policy.at_most)
            })),
            None => Source::whole(K::fetch),
        };
        let follow: Follow<K, K::Data, K::Error> =
            Rc::new(|key, channel| key.follow(Feed(channel)));
        let kind = Rc::new(Kind::<K> {
            family: Family::asking(
                kinds.home,
                name,
                policy.rules,
                source,
                Some(follow),
                self.lasting(policy.keep),
                self.teller(policy.keep),
            ),
            keep: policy.keep,
        });
        let family = kind.family.clone();
        if page::is_written() && !policy.keep.is_some_and(|keep| keep.is_in_pages) {
            family.silence();
        }
        kind.take_up(&kinds);
        kinds.by_type.borrow_mut().insert(TypeId::of::<K>(), kind);
        family
    }

    /// Says that what is held of `key` may no longer be true. It is asked for again at once if something reads it, in place of a request already on its way, and otherwise the next time something does.
    #[track_caller]
    pub fn invalidate<K: Fetch>(self, key: &K) {
        if let Some(family) = self.known::<K>() {
            family.invalidate(key);
        }
    }

    /// [Invalidates](Self::invalidate) every key of a type.
    #[track_caller]
    pub fn invalidate_all<K: Fetch>(self) {
        self.invalidate_where(|_: &K| true);
    }

    /// [Invalidates](Self::invalidate) the keys of a type that `chosen` picks.
    #[track_caller]
    pub fn invalidate_where<K: Fetch>(self, chosen: impl Fn(&K) -> bool + 'static) {
        if let Some(family) = self.known::<K>() {
            family.invalidate_where(chosen);
        }
    }

    /// Puts `data` in place of what is held of `key`, as fresh as if it had just arrived. A request on its way is given up on: it was asked before this was known.
    #[track_caller]
    pub fn set<K: Fetch>(self, key: K, data: K::Data) {
        self.family::<K>().set(key, data, Location::caller());
    }

    /// What is held of `key`, however old, asking for nothing and following nothing.
    #[track_caller]
    pub fn peek<K: Fetch>(self, key: &K) -> Option<Rc<K::Data>> {
        self.found::<K>()?.peek(key)
    }

    /// Asks for `key` ahead of whatever will read it, unless what is held of it is fresh. The request is carried through though nobody reads it, and joined by whoever asks meanwhile.
    #[track_caller]
    pub fn prefetch<K: Fetch>(self, key: K) {
        self.family::<K>().prefetch(key, Location::caller());
    }

    /// What is held of `key` if it is fresh, or what a request answers, for code that waits for it. It is asked for at the call, retried as its policy says, and given up on when the future is dropped and nothing else reads it.
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use telar_remote_core::{Fetch, remote_cache};
    /// # #[derive(Clone, PartialEq, Eq, Hash)]
    /// # struct EmailTaken { email: String }
    /// # impl Fetch for EmailTaken {
    /// #     type Data = bool;
    /// #     type Error = Infallible;
    /// #     async fn fetch(self) -> Result<bool, Infallible> { Ok(false) }
    /// # }
    /// async fn check(email: String) -> &'static str {
    ///     match remote_cache().load(EmailTaken { email }).await {
    ///         Ok(taken) if *taken => "Somebody has that address",
    ///         _ => "",
    ///     }
    /// }
    /// ```
    ///
    /// # Panics
    ///
    /// The future does, when the one that fetches does.
    #[track_caller]
    pub fn load<K: Fetch>(
        self,
        key: K,
    ) -> impl Future<Output = Result<Rc<K::Data>, K::Error>> + use<K> {
        self.family::<K>().load(key, Location::caller())
    }

    /// Lets go of everything held, as when somebody signs out, what is [kept across runs](Keep) and what waits [to be sent](crate::Outbox) with it. What something still reads goes back to loading and is asked for again, and every write that has yet to end is given up on, sent or not.
    #[track_caller]
    pub fn clear(self) {
        let held = self.kinds();
        held.unread.take();
        held.to_take_up.take();
        let kinds = held.all();
        reactive_core::batch(|| {
            match held.runs.get() {
                #[cfg(feature = "storage")]
                Some(runs) => runs.clear_all(),
                #[cfg(not(feature = "storage"))]
                Some(runs) => runs.clear(),
                None => {
                    #[cfg(feature = "storage")]
                    crate::outbox::clear_left(held.home, held.leaves);
                }
            }
            for kind in kinds {
                kind.clear();
            }
        });
        #[cfg(feature = "storage")]
        held.records.clear();
    }

    /// Has `answer` answer for a type in place of its [`Fetch::fetch`], in this cache alone and from the next request on. Everything around it is what ships, retries and ages included, so a test, a preview or an application shown with no server runs the same code. Nothing is [followed](Fetch::follow) from then on but through [`follow_with`](Self::follow_with).
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use telar_remote_core::{Fetch, remote_cache};
    /// # #[derive(Clone, PartialEq, Eq, Hash)]
    /// # struct Todos { page: u32 }
    /// # impl Fetch for Todos {
    /// #     type Data = Vec<String>;
    /// #     type Error = Infallible;
    /// #     async fn fetch(self) -> Result<Vec<String>, Infallible> { Ok(Vec::new()) }
    /// # }
    /// remote_cache().answer_with(|todos: Todos| async move {
    ///     Ok(vec![format!("The first of page {}", todos.page)])
    /// });
    /// ```
    #[track_caller]
    pub fn answer_with<K: Fetch, F>(self, answer: impl Fn(K) -> F + 'static)
    where
        F: Future<Output = Result<K::Data, K::Error>> + 'static,
    {
        self.family::<K>().ask_through(Source::whole(answer));
    }

    /// [`answer_with`](Self::answer_with) for a list that arrives a page at a time, in place of its [`FetchPages::fetch_page`]. It is handed the key and what the page is asked for with, `None` for the first.
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use telar_remote_core::{FetchPages, Page, remote_cache};
    /// # #[derive(Clone, PartialEq, Eq, Hash)]
    /// # struct Messages { chat: u32 }
    /// # impl FetchPages for Messages {
    /// #     type Item = String;
    /// #     type Cursor = u32;
    /// #     type Error = Infallible;
    /// #     async fn fetch_page(self, _: Option<u32>) -> Result<Page<String, u32>, Infallible> {
    /// #         Ok(Page { items: Vec::new(), next: None, previous: None })
    /// #     }
    /// # }
    /// remote_cache().answer_pages_with(|_: Messages, at| async move {
    ///     let page = at.unwrap_or(0);
    ///     Ok(Page {
    ///         items: vec![format!("The first of page {page}")],
    ///         next: Some(page + 1),
    ///         previous: None,
    ///     })
    /// });
    /// ```
    #[track_caller]
    pub fn answer_pages_with<P: FetchPages, F>(
        self,
        answer: impl Fn(P, Option<P::Cursor>) -> F + 'static,
    ) where
        F: Future<Output = Result<Page<P::Item, P::Cursor>, P::Error>> + 'static,
    {
        let at_most = <P as Fetch>::policy().at_most;
        let answer = Rc::new(answer);
        let ask = move |key: P, extent| {
            let answer = Rc::clone(&answer);
            let fetch = move |at| answer(key.clone(), at);
            Box::pin(gather(extent, at_most, fetch)) as LocalFuture<_>
        };
        self.family::<P>().ask_through(Source::Pages(Rc::new(ask)));
    }

    /// Has `follow` tell of a type by itself in place of its [`Fetch::follow`], in this cache alone. What is read already is followed from now on.
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use telar_remote_core::{Feed, Fetch, remote_cache};
    /// # #[derive(Clone, PartialEq, Eq, Hash)]
    /// # struct Todos { page: u32 }
    /// # impl Fetch for Todos {
    /// #     type Data = Vec<String>;
    /// #     type Error = Infallible;
    /// #     async fn fetch(self) -> Result<Vec<String>, Infallible> { Ok(Vec::new()) }
    /// # }
    /// remote_cache().follow_with(|_: Todos, feed: Feed<Todos>| async move {
    ///     feed.edit(|rows| rows.push("Written by somebody else".to_owned()));
    ///     std::future::pending().await
    /// });
    /// ```
    #[track_caller]
    pub fn follow_with<K: Fetch, F>(self, follow: impl Fn(K, Feed<K>) -> F + 'static)
    where
        F: Future<Output = Result<(), K::Error>> + 'static,
    {
        let follow =
            move |key, channel| Some(Box::pin(follow(key, Feed(channel))) as LocalFuture<_>);
        self.family::<K>().follow_through(Some(Rc::new(follow)));
    }

    /// Has `answer` answer for a mutation in place of its [`Mutate::send`], as [`answer_with`](Self::answer_with) does for a resource. It is handed what was run and which run it is.
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use telar_remote_core::{Changed, Mutate, RunId, remote_cache};
    /// # #[derive(Clone)]
    /// # struct RenameTodo { id: u32, title: String }
    /// # impl Mutate for RenameTodo {
    /// #     type Output = String;
    /// #     type Error = Infallible;
    /// #     async fn send(self, _: RunId) -> Result<String, Infallible> { Ok(self.title) }
    /// #     fn changes(&self, _: Result<&String, &Infallible>, _: &mut Changed) {}
    /// # }
    /// remote_cache().answer_mutation_with(|rename: RenameTodo, _run| async move {
    ///     Ok(rename.title.to_uppercase())
    /// });
    /// ```
    #[track_caller]
    pub fn answer_mutation_with<M: Mutate, F>(self, answer: impl Fn(M, RunId) -> F + 'static)
    where
        F: Future<Output = Result<M::Output, M::Error>> + 'static,
    {
        let sender: Sender<M> = Rc::new(move |input, run| Box::pin(answer(input, run)));
        self.runs().send_through(TypeId::of::<M>(), Rc::new(sender));
    }

    /// Sends the runs of `M` that the application ended before the server answered, in the order they were made and before those made since, and shows what they [draft](Mutate::draft) meanwhile. An application says it as it starts, of each mutation with an [`Outbox`](crate::Outbox): what nobody resumes is kept, and named in the log.
    ///
    /// Nothing of what one of them was given is lost where two of the application's processes run at once: each sends what it ran, and takes over what one that is gone left.
    ///
    /// # Panics
    ///
    /// If the policy of `M` has no outbox.
    #[cfg(feature = "storage")]
    #[track_caller]
    pub fn resume<M: Mutate>(self) {
        let outbox = M::policy().outbox.unwrap_or_else(|| {
            panic!(
                "{} has no outbox to resume: its policy says `.outbox(Outbox::named(…))`",
                type_name::<M>()
            )
        });
        self.runs().queue().know(outbox, Location::caller());
    }

    /// The runs the server refused, or that no version of the application reads, following them: those of mutations with an [`Outbox`](crate::Outbox) alone. Each stays, from one run of the application to the next, until it is run again or let go of.
    #[cfg(feature = "storage")]
    #[track_caller]
    pub fn refused_runs(self) -> Vec<crate::RefusedRun> {
        crate::RefusedRun::all_of(self.runs().queue())
    }
}

reactive_core::dropless_thread_local! {
    static SHARED: Cell<Option<RemoteCache>> = const { Cell::new(None) };
}

reactive_core::surface_local! {
    /// The active surface's own cache, in place of the thread's while it has one.
    slot OWN: Option<RemoteCache> = None;
    access with_own, with_own_ref;
    context RemoteCacheContext;
}

/// The cache in force: the thread's, shared by every window, or the active surface's own where it was given one, as every preview and every test of an application is.
pub fn remote_cache() -> RemoteCache {
    surface_cache().unwrap_or_else(shared_cache)
}

/// The cache of the active surface alone, if it has one.
pub fn surface_cache() -> Option<RemoteCache> {
    with_own_ref(|own| *own).filter(|own| own.is_open())
}

/// Has the active surface read `cache` in place of the thread's: that of the surface it is shown in, whose clock it follows as well.
pub fn share_surface_cache(cache: RemoteCache) {
    with_own(|own| *own = Some(cache));
}

/// Where a cache leaves what another run of the application is to find: what is [kept across runs](Keep), and the writes that [outlive it](crate::Outbox).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leaves {
    /// In the application's files, or the browser's own storage. In memory where it has none.
    InFiles,
    /// In the memory of the thread, for an application in a test: the next one started there finds it.
    InMemory,
    /// Nowhere: it goes with the cache, as for a preview.
    Nothing,
}

/// Has the caches made before there was any witness have theirs, those that were used.
#[cfg(feature = "panels")]
pub(crate) fn witness_used() {
    let is_used = |kinds: Rc<Kinds>| kinds.runs.get().is_some() || !kinds.all().is_empty();
    for cache in SHARED.get().into_iter().chain(surface_cache()) {
        if cache.0.get().is_some_and(is_used) {
            cache.witness();
        }
    }
}

/// Lets go of what caches left in memory, so what runs next on the thread finds nothing.
pub fn forget_left() {
    #[cfg(feature = "storage")]
    {
        crate::lasting::forget();
        crate::outbox::forget();
    }
}

/// Gives the active surface a cache of its own, which goes with it, so what it shows shares neither data nor requests with anything else on the thread, and follows the surface's own clock, connection and held work.
pub fn open_surface_cache(leaves: Leaves) {
    let surface = current_surface();
    let owner = in_surface_world(|| owner_scope().id());
    share_surface_cache(RemoteCache::make(Home { surface, owner }, leaves));
}

fn shared_cache() -> RemoteCache {
    if let Some(shared) = SHARED.get().filter(|shared| shared.is_open()) {
        return shared;
    }
    // In the ambient world, which no window that closes ends.
    let owner = enter_surface(None, || detached(|| root_scope().id()));
    let home = Home {
        surface: None,
        owner,
    };
    let shared = RemoteCache::make(home, Leaves::InFiles);
    SHARED.set(Some(shared));
    shared
}

/// What the thread's cache holds that is kept, `None` for nothing at all.
pub(crate) fn write_down() -> Option<Shelves> {
    let shared = SHARED.get().filter(|shared| shared.is_open())?;
    let kinds = shared.kinds();
    // What nothing here has used yet is handed on as it came.
    let mut shelves = kinds.shelves(crate::keep::read).clone();
    let by_type = kinds.by_type.borrow();
    shelves.extend(
        by_type
            .values()
            .filter_map(|kind| kind.write_down())
            .map(|(name, shelf)| (name.to_owned(), shelf)),
    );
    (!shelves.is_empty()).then_some(shelves)
}

/// [`write_down`] of what a page is to have.
pub(crate) fn write_page_down() -> Option<Shelves> {
    let shared = SHARED.get().filter(|shared| shared.is_open())?;
    let shelves: Shelves = shared
        .kinds()
        .all()
        .iter()
        .filter_map(|kind| kind.write_page_down())
        .map(|(name, shelf)| (name.to_owned(), shelf))
        .collect();
    (!shelves.is_empty()).then_some(shelves)
}

pub(crate) fn page_requests() -> PageRequests {
    let mut requests = PageRequests::default();
    if let Some(shared) = SHARED.get().filter(|shared| shared.is_open()) {
        for kind in shared.kinds().all() {
            kind.tell_requests(&mut requests);
        }
    }
    requests
}

/// Puts what [`write_down`](crate::engine::write_down) wrote in the cache of the thread, as old as it was: each resource as it is first used, or now if it has been. What this program already asked for stays.
pub fn take_up(written: &str) {
    shared_cache().kinds().take_up(written);
}

/// Puts what [`write_page_down`](crate::engine::write_page_down) wrote in the cache of the thread, where it counts as fresh until [`leave_page`]: the first tree is the one the page was written from.
pub fn take_page_up(written: &str) {
    let kinds = shared_cache().kinds();
    kinds.is_of_page.set(true);
    kinds.take_up(written);
}

/// Has what the page came with be asked for again by whatever reads it, now that the tree built from it stands.
pub fn leave_page() {
    let Some(shared) = SHARED.get().filter(|shared| shared.is_open()) else {
        return;
    };
    let kinds = shared.kinds();
    if kinds.is_of_page.replace(false) {
        reactive_core::batch(|| kinds.all().iter().for_each(|kind| kind.leave_page()));
    }
}

/// Has the next cache asked for be that of another process of the application. Answers what ends the one there was.
#[cfg(test)]
pub(crate) fn set_shared_aside() -> impl FnOnce() {
    let shared = SHARED.take().filter(|shared| shared.is_open());
    move || {
        if let Some(shared) = shared {
            shared.home().end();
        }
    }
}

/// Ends the thread's cache as the application that made it does, so the next one asked for is that of another run.
#[cfg(test)]
pub(crate) fn end_shared() {
    set_shared_aside()();
}

#[cfg(test)]
#[path = "cache.test.rs"]
mod tests;
