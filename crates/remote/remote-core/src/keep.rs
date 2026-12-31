//! [`Keep`]: how the entries of a resource are written down, so another program finds them.

use std::any::type_name;
use std::fmt;
use std::time::Duration;

use rustc_hash::FxHashMap;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::family::Held;
use crate::{Fetch, cache};

/// That a resource is written down, and how: under a name, as JSON, with a version. [`Policy::keep`](crate::Policy::keep) takes it.
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use telar_remote_core::{Fetch, Keep, Policy};
/// # use std::convert::Infallible;
///
/// #[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
/// struct Todos {
///     page: u32,
/// }
///
/// impl Fetch for Todos {
///     type Data = Vec<String>;
///     type Error = Infallible;
///     # async fn fetch(self) -> Result<Vec<String>, Infallible> { Ok(Vec::new()) }
///
///     fn policy() -> Policy<Self> {
///         Policy::new().keep(Keep::named("todos", 1))
///     }
/// }
/// ```
pub struct Keep<K: Fetch> {
    pub(crate) name: &'static str,
    pub(crate) version: u32,
    /// How old what the last run of the application left may be, `None` where it leaves nothing.
    pub(crate) across_runs: Option<Duration>,
    pub(crate) is_in_pages: bool,
    pub(crate) write_key: fn(&K) -> serde_json::Result<String>,
    pub(crate) read_key: fn(&str) -> serde_json::Result<K>,
    pub(crate) write_data: fn(&K::Data) -> serde_json::Result<String>,
    pub(crate) read_data: fn(&str) -> serde_json::Result<K::Data>,
    pub(crate) read_shelves: fn(&str) -> Option<Shelves>,
}

// Hand-written, because `#[derive]` would bound these on `K`, which names what is kept.
impl<K: Fetch> Clone for Keep<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Fetch> Copy for Keep<K> {}

impl<K: Fetch> fmt::Debug for Keep<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keep")
            .field("name", &self.name)
            .field("version", &self.version)
            .field("across_runs", &self.across_runs)
            .field("is_in_pages", &self.is_in_pages)
            .finish()
    }
}

/// A key and its data, each as JSON.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    key: String,
    data: String,
}

impl<K: Fetch> Keep<K> {
    /// Kept as `name`, which no other resource of the application is, and written as `version`. Raise the version when the key or the data is written as something else: what another version wrote is asked for again.
    pub fn named(name: &'static str, version: u32) -> Self
    where
        K: Serialize + DeserializeOwned,
        K::Data: Serialize + DeserializeOwned,
    {
        Self {
            name,
            version,
            across_runs: None,
            is_in_pages: false,
            write_key: |key| serde_json::to_string(key),
            read_key: |key| serde_json::from_str(key),
            write_data: |data| serde_json::to_string(data),
            read_data: |data| serde_json::from_str(data),
            read_shelves: read,
        }
    }

    /// Has another run of the application find it, up to `max_age` after it arrived: it is shown at once, as old as it is, and asked for if that is more than it is fresh for. With no network it is what there is to show.
    ///
    /// It is written to a file, or to the browser's own storage, where whoever can read the person's files can read it: leave it out for what they would not want found there. [`RemoteCache::clear`](crate::RemoteCache::clear) removes all of it, and a system short of room may as well.
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use serde::{Deserialize, Serialize};
    /// # use telar_remote_core::{Fetch, Keep, Policy};
    /// # #[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
    /// # struct Todos { page: u32 }
    /// # impl Fetch for Todos {
    /// #     type Data = Vec<String>;
    /// #     type Error = Infallible;
    /// #     async fn fetch(self) -> Result<Vec<String>, Infallible> { Ok(Vec::new()) }
    /// # }
    /// const WEEK: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);
    ///
    /// let policy = Policy::<Todos>::new().keep(Keep::named("todos", 1).across_runs(WEEK));
    /// ```
    #[cfg(feature = "storage")]
    pub fn across_runs(self, max_age: Duration) -> Self {
        Self {
            across_runs: Some(max_age),
            ..self
        }
    }

    /// Has a page that is written ahead of time (`cargo telar build --prerender`) written with it: the build asks for it and waits, the page shows it before the application has loaded, and the application starts from it and asks for it again once it runs. One that does not arrive fails the build.
    ///
    /// Without it a page is written showing it loading and nobody is asked, so a build needs a network only where a resource says so. Everybody who opens the page is served the same: leave it out for what is one person's.
    pub fn in_pages(self) -> Self {
        Self {
            is_in_pages: true,
            ..self
        }
    }

    pub(crate) fn write_down(&self, held: Vec<Held<K, K::Data>>) -> Shelf {
        let written = held.iter().map(|held| {
            Ok(Written {
                record: Record {
                    key: (self.write_key)(&held.key)?,
                    data: (self.write_data)(&held.data)?,
                },
                age_ms: held.age.as_millis().try_into().unwrap_or(u64::MAX),
                is_outdated: held.is_outdated,
            })
        });
        let entries = written
            .collect::<serde_json::Result<_>>()
            .unwrap_or_else(|error| {
                tracing::warn!(
                    "what is held of {} cannot be written down, so it is asked for again: {error}",
                    type_name::<K>()
                );
                Vec::new()
            });
        Shelf {
            version: self.version,
            entries,
        }
    }

    /// What can still be read of `shelf`, nothing of one another version wrote.
    pub(crate) fn read_back(&self, shelf: Shelf) -> Vec<Held<K, K::Data>> {
        if shelf.version != self.version {
            return Vec::new();
        }
        let read = shelf.entries.into_iter().map(|written| {
            Ok(Held {
                key: (self.read_key)(&written.record.key)?,
                data: (self.read_data)(&written.record.data)?.into(),
                age: Duration::from_millis(written.age_ms),
                is_outdated: written.is_outdated,
            })
        });
        read.collect::<serde_json::Result<_>>()
            .unwrap_or_else(|error| {
                tracing::warn!(
                    "what was written down of {} cannot be read, so it is asked for again: {error}",
                    type_name::<K>()
                );
                Vec::new()
            })
    }
}

/// What was held of one resource.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Shelf {
    version: u32,
    entries: Vec<Written>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Written {
    record: Record,
    age_ms: u64,
    /// Whether it was to be asked for again whatever its age.
    is_outdated: bool,
}

impl Shelf {
    /// Has all of it be asked for again.
    pub(crate) fn outdate(&mut self) {
        for entry in &mut self.entries {
            entry.is_outdated = true;
        }
    }
}

/// What was held of every resource that is [kept](Keep), by name.
pub(crate) type Shelves = FxHashMap<String, Shelf>;

/// Everything the cache of the thread holds that is [kept](Keep), written down for [`take_up`](crate::engine::take_up) in a program that takes this one's place. `None` where it holds none of it.
pub fn write_down() -> Option<String> {
    let shelves = cache::write_down()?;
    serde_json::to_string(&shelves).ok()
}

pub(crate) fn read(written: &str) -> Option<Shelves> {
    serde_json::from_str(written)
        .inspect_err(|error| tracing::warn!("what was held of remote data cannot be read: {error}"))
        .ok()
}

/// [`write_down`] for a page: what is kept [in pages](Keep::in_pages) alone, to be asked for again by whoever opens it.
pub fn write_page_down() -> Option<String> {
    let shelves = cache::write_page_down()?;
    serde_json::to_string(&shelves).ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "keep.test.rs"]
mod tests;
