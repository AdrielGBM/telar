//! [`RemoteCache`]: every resource a thread holds, or one surface apart from the rest, and which of them is read.

use std::any::{Any, TypeId, type_name};
use std::cell::{Cell, OnceCell, RefCell};
use std::future::Future;
use std::panic::Location;
use std::rc::Rc;

use reactive_core::{
    Kept, current_surface, detached, enter_surface, in_surface_world, owner_scope, root_scope,
    with_owner,
};
use rustc_hash::FxHashMap;

use crate::family::{Family, Follow, Home, Source};
use crate::keep::{Shelf, Shelves};
use crate::mutation::Sender;
use crate::pages::gather;
use crate::runs::Runs;
use crate::{Feed, Fetch, FetchPages, Keep, LocalFuture, Mutate, Page, RunId};

type FamilyOf<K> = Family<K, <K as Fetch>::Data, <K as Fetch>::Error>;

trait AnyFamily {
    fn clear(&self);
    /// What it holds, by the name it is kept under, if it is.
    fn write_down(&self) -> Option<(&'static str, Shelf)>;
    /// Takes what was written down under its name, if anything was.
    fn take_up(&self, shelves: &mut Shelves);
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

    fn take_up(&self, shelves: &mut Shelves) {
        let Some(keep) = self.keep else {
            return;
        };
        if let Some(shelf) = shelves.remove(keep.name) {
            for held in keep.read_back(shelf) {
                self.family.take_up(held);
            }
        }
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
    by_type: RefCell<FxHashMap<TypeId, Rc<dyn AnyFamily>>>,
    /// The type kept under each name.
    names: RefCell<FxHashMap<&'static str, &'static str>>,
    /// What was written down by another program of the resources not used yet.
    to_take_up: RefCell<Shelves>,
    /// The writes under way, made as the first is run.
    runs: OnceCell<Rc<Runs>>,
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
    fn make(home: Home) -> Self {
        let kinds = Rc::new(Kinds {
            home,
            by_type: RefCell::default(),
            names: RefCell::default(),
            to_take_up: RefCell::default(),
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
        Rc::clone(kinds.runs.get_or_init(|| Runs::new(self, kinds.home)))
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
                let waits = |keep: Keep<K>| kinds.to_take_up.borrow().contains_key(keep.name);
                <K as Fetch>::policy()
                    .keep
                    .is_some_and(waits)
                    .then(|| self.make_family())
            }
        }
    }

    /// The entries of `K`, made with its policy the first time they are asked for.
    #[track_caller]
    pub(crate) fn family<K: Fetch>(self) -> FamilyOf<K> {
        self.found::<K>().unwrap_or_else(|| self.make_family())
    }

    #[track_caller]
    fn make_family<K: Fetch>(self) -> FamilyOf<K> {
        let kinds = self.kinds();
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
            family: Family::asking(kinds.home, name, policy.rules, source, Some(follow)),
            keep: policy.keep,
        });
        let family = kind.family.clone();
        kind.take_up(&mut kinds.to_take_up.borrow_mut());
        kinds.by_type.borrow_mut().insert(TypeId::of::<K>(), kind);
        family
    }

    /// Says that what is held of `key` may no longer be true. It is asked for again at once if something reads it, in place of a request already on its way, and otherwise the next time something does.
    #[track_caller]
    pub fn invalidate<K: Fetch>(self, key: &K) {
        if let Some(family) = self.found::<K>() {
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
    pub fn invalidate_where<K: Fetch>(self, chosen: impl Fn(&K) -> bool) {
        if let Some(family) = self.found::<K>() {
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

    /// Lets go of everything held, as when somebody signs out. What something still reads goes back to loading and is asked for again, and every write that has yet to end is given up on, sent or not.
    #[track_caller]
    pub fn clear(self) {
        let held = self.kinds();
        held.to_take_up.take();
        let kinds: Vec<_> = held.by_type.borrow().values().cloned().collect();
        reactive_core::batch(|| {
            if let Some(runs) = held.runs.get() {
                runs.clear();
            }
            for kind in kinds {
                kind.clear();
            }
        });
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

/// Gives the active surface a cache of its own, which goes with it, so what it shows shares neither data nor requests with anything else on the thread, and follows the surface's own clock, connection and held work.
pub fn open_surface_cache() {
    let surface = current_surface();
    let owner = in_surface_world(|| owner_scope().id());
    share_surface_cache(RemoteCache::make(Home { surface, owner }));
}

fn shared_cache() -> RemoteCache {
    if let Some(shared) = SHARED.get().filter(|shared| shared.is_open()) {
        return shared;
    }
    // In the ambient world, which no window that closes ends.
    let owner = enter_surface(None, || detached(|| root_scope().id()));
    let shared = RemoteCache::make(Home {
        surface: None,
        owner,
    });
    SHARED.set(Some(shared));
    shared
}

/// What the thread's cache holds that is kept, `None` for nothing at all.
pub(crate) fn write_down() -> Option<Shelves> {
    let shared = SHARED.get().filter(|shared| shared.is_open())?;
    let kinds = shared.kinds();
    // What nothing here has used yet is handed on as it came.
    let mut shelves = kinds.to_take_up.borrow().clone();
    let by_type = kinds.by_type.borrow();
    shelves.extend(
        by_type
            .values()
            .filter_map(|kind| kind.write_down())
            .map(|(name, shelf)| (name.to_owned(), shelf)),
    );
    (!shelves.is_empty()).then_some(shelves)
}

pub(crate) fn take_up(mut shelves: Shelves) {
    let kinds = shared_cache().kinds();
    let used: Vec<_> = kinds.by_type.borrow().values().cloned().collect();
    for kind in used {
        kind.take_up(&mut shelves);
    }
    kinds.to_take_up.replace(shelves);
}

#[cfg(test)]
#[path = "cache.test.rs"]
mod tests;
