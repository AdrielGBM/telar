//! [`Keep`]: how the entries of a resource are written down, so another program finds them.

use std::any::type_name;
use std::fmt;
use std::time::Duration;

use rustc_hash::FxHashMap;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::family::Held;
use crate::{Fetch, cache};

type Read<K> = (K, <K as Fetch>::Data);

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
    write: fn(&K, &K::Data) -> serde_json::Result<Record>,
    read: fn(&Record) -> serde_json::Result<Read<K>>,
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
            write: |key, data| {
                Ok(Record {
                    key: serde_json::to_string(key)?,
                    data: serde_json::to_string(data)?,
                })
            },
            read: |record| {
                Ok((
                    serde_json::from_str(&record.key)?,
                    serde_json::from_str(&record.data)?,
                ))
            },
        }
    }

    pub(crate) fn write_down(&self, held: Vec<Held<K, K::Data>>) -> Shelf {
        let written = held.iter().map(|held| {
            Ok(Written {
                record: (self.write)(&held.key, &held.data)?,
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
            let (key, data) = (self.read)(&written.record)?;
            Ok(Held {
                key,
                data: data.into(),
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

/// What was held of every resource that is [kept](Keep), by name.
pub(crate) type Shelves = FxHashMap<String, Shelf>;

/// Everything the cache of the thread holds that is [kept](Keep), written down for [`take_up`](crate::engine::take_up) in a program that takes this one's place. `None` where it holds none of it.
pub fn write_down() -> Option<String> {
    let shelves = cache::write_down()?;
    serde_json::to_string(&shelves).ok()
}

/// Puts what [`write_down`] wrote in the cache of the thread, as old as it was: each resource as it is first used, or now if it has been. What this program already asked for stays.
pub fn take_up(written: &str) {
    match serde_json::from_str(written) {
        Ok(shelves) => cache::take_up(shelves),
        Err(error) => tracing::warn!("what was held of remote data cannot be read: {error}"),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "keep.test.rs"]
mod tests;
