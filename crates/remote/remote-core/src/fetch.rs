//! [`Fetch`]: a type of key that says what it fetches, and its [`Policy`].

use std::fmt;
use std::future::Future;
use std::hash::Hash;
use std::pin::Pin;
use std::time::Duration;

use crate::asking::Tries;
use crate::life::Rules;
use crate::pages::Extent;
use crate::{Failure, Feed, FetchPages, Keep};

/// A future of the UI thread, which need not be `Send`, boxed for a trait that is used through a `dyn`: `Box::pin(async move { … })` makes one.
pub type LocalFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// A resource, declared by the type of its key: what it fetches, how, and when it is asked for again.
///
/// [`fetch`](Self::fetch) is handed the key and nothing else, so whatever the request depends on has to be in it, and two places that read equal keys share one request and one copy of the data.
///
/// ```
/// use std::time::Duration;
/// use telar_remote_core::{Failure, Fetch, Policy, Retry};
///
/// #[derive(Clone, Debug, PartialEq)]
/// struct Unreachable;
///
/// impl Failure for Unreachable {
///     fn retry(&self) -> Retry {
///         Retry::Backoff
///     }
/// }
///
/// #[derive(Clone, PartialEq, Eq, Hash)]
/// struct Todos {
///     page: u32,
/// }
///
/// impl Fetch for Todos {
///     type Data = Vec<String>;
///     type Error = Unreachable;
///
///     async fn fetch(self) -> Result<Vec<String>, Unreachable> {
///         Ok(vec![format!("The first of page {}", self.page)])
///     }
///
///     fn policy() -> Policy<Self> {
///         Policy::new().fresh_for(Duration::from_secs(60))
///     }
/// }
/// ```
///
/// A list that arrives a page at a time is a [`FetchPages`], which is one of these as well.
pub trait Fetch: Clone + Eq + Hash + 'static {
    /// What arrives. Compared with what was there, so that nothing is woken by a refresh that changed nothing.
    type Data: PartialEq + 'static;

    /// Why it may not.
    type Error: Failure;

    /// Asks for it. The future is polled on the UI thread, so nothing in it has to be `Send`, and it is dropped where it stands when nobody waits for it any more, which is what aborts a request. An `async fn` implements it.
    fn fetch(self) -> impl Future<Output = Result<Self::Data, Self::Error>> + 'static;

    /// Hears of it by itself, for a server that says what changes: a future that holds a socket or a stream of events open and tells `feed` what comes through. `None`, unless it says otherwise, for what is only ever asked for.
    ///
    /// It runs while a component reads the resource, once however many do. It starts before the resource is asked for, so nothing that happens between the two is lost. One that ends with an error is started again after a while, as long as it takes, and the resource is asked for whole then, for what was missed; one that says [nothing would change](crate::Retry::Never) or that ends well is not, until somebody [refreshes](crate::Remote::refresh).
    ///
    /// ```
    /// use telar_remote_core::{Feed, Fetch, LocalFuture};
    /// # use std::convert::Infallible;
    ///
    /// #[derive(Clone, PartialEq)]
    /// struct Message {
    ///     id: u32,
    ///     text: String,
    /// }
    ///
    /// #[derive(Clone, PartialEq, Eq, Hash)]
    /// struct Messages {
    ///     chat: u32,
    /// }
    /// # struct Socket;
    /// # impl Socket {
    /// #     async fn open(_: String) -> Result<Self, Infallible> { Ok(Self) }
    /// #     async fn next(&mut self) -> Result<Message, Infallible> { std::future::pending().await }
    /// # }
    ///
    /// impl Fetch for Messages {
    ///     type Data = Vec<Message>;
    ///     type Error = Infallible;
    ///     # async fn fetch(self) -> Result<Vec<Message>, Infallible> { Ok(Vec::new()) }
    ///
    ///     fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), Infallible>>> {
    ///         Some(Box::pin(async move {
    ///             let mut socket = Socket::open(format!("/chats/{}/events", self.chat)).await?;
    ///             loop {
    ///                 let new = socket.next().await?;
    ///                 feed.edit(move |messages| {
    ///                     if messages.iter().all(|message| message.id != new.id) {
    ///                         messages.push(new.clone());
    ///                     }
    ///                 });
    ///             }
    ///         }))
    ///     }
    /// }
    /// ```
    fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), Self::Error>>> {
        let _ = feed;
        None
    }

    /// When it is asked for again, retried and forgotten: [`Policy::new`] unless it says otherwise.
    fn policy() -> Policy<Self> {
        Policy::new()
    }
}

/// When a resource is asked for again, how many times it is retried and how long it is kept unread.
pub struct Policy<K: Fetch> {
    pub(crate) rules: Rules,
    pub(crate) keep: Option<Keep<K>>,
    /// How many pages of a list are held at a time.
    pub(crate) at_most: Option<usize>,
    pub(crate) gather: Option<Gather<K>>,
}

/// Asks for a list that arrives in pages, and holds so many of them at most.
type Gather<K> = fn(
    K,
    Extent<<K as Fetch>::Data>,
    Option<usize>,
) -> LocalFuture<Result<<K as Fetch>::Data, <K as Fetch>::Error>>;

// Hand-written, because `#[derive]` would bound these on `K`, which names whose policy it is.
impl<K: Fetch> fmt::Debug for Policy<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Policy")
            .field("rules", &self.rules)
            .field("keep", &self.keep)
            .finish()
    }
}

impl<K: Fetch> Clone for Policy<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Fetch> Copy for Policy<K> {}

impl<K: Fetch> Default for Policy<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Fetch> Policy<K> {
    /// Fresh for 30 seconds, retried three times, never asked for by the clock, forgotten five minutes after nobody reads it, and held back while there is no network.
    pub fn new() -> Self {
        Self {
            rules: Rules::default(),
            keep: None,
            at_most: None,
            gather: None,
        }
    }

    fn ruled(self, rules: Rules) -> Self {
        Self { rules, ..self }
    }

    /// How long what arrived is taken to be true. Past it, it is asked for again when it is next read, when somebody comes back to the application and when the network returns, and shown meanwhile. Zero asks each of those times.
    pub fn fresh_for(self, time: Duration) -> Self {
        self.ruled(Rules {
            fresh_for: Some(time),
            ..self.rules
        })
    }

    /// For what does not age: it is asked for again only once it is [invalidated](crate::RemoteCache::invalidate).
    pub fn fresh_until_invalidated(self) -> Self {
        self.ruled(Rules {
            fresh_for: None,
            ..self.rules
        })
    }

    /// Asks for it again each time `time` passes since it last arrived or failed, fresh or not, while something reads it and somebody can see the application.
    pub fn every(self, time: Duration) -> Self {
        self.ruled(Rules {
            every: Some(time),
            ..self.rules
        })
    }

    /// How long it is kept once nothing reads it, to be shown at once if something does again.
    pub fn unused_for(self, time: Duration) -> Self {
        self.ruled(Rules {
            unused_for: time,
            ..self.rules
        })
    }

    /// How many times in a row it is tried again by itself, for an error that [says so](Failure::retry), before it is taken to have failed. Zero never tries again.
    pub fn retries(self, times: u32) -> Self {
        self.ruled(Rules {
            tries: Tries {
                limit: Some(times),
                ..self.rules.tries
            },
            ..self.rules
        })
    }

    /// For what answers with no network, such as a file or a server on the same machine: it is asked for offline as it is online.
    pub fn answers_offline(self) -> Self {
        self.ruled(Rules {
            needs_network: false,
            ..self.rules
        })
    }

    /// Has what is held of it written down, so it is not asked for again as a build takes the place of another under `cargo telar dev`, and is there the next time the application runs if it [says so](Keep): see [`Keep`].
    pub fn keep(self, keep: Keep<K>) -> Self {
        Self {
            keep: Some(keep),
            ..self
        }
    }

    pub(crate) fn in_pages(self, gather: Gather<K>) -> Self {
        Self {
            gather: Some(gather),
            ..self
        }
    }
}

impl<P: FetchPages> Policy<P> {
    /// How many pages of a list are held at a time. Past them, loading one at an end lets go of one at the other, which is asked for again as it is come back to. One the page beside it names no way back to stays, so both [`Page::next`](crate::Page::next) and [`Page::previous`](crate::Page::previous) have to be answered.
    ///
    /// # Panics
    ///
    /// For zero.
    pub fn at_most(self, pages: usize) -> Self {
        assert!(pages > 0, "a list holds a page at least");
        Self {
            at_most: Some(pages),
            ..self
        }
    }
}
