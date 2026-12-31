//! [`Outbox`]: how the runs of a mutation are written down before they are sent, so one the application ends before the server answers it is sent by the next.

mod place;
mod queue;

use std::any::type_name;
use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Mutate;

pub(crate) use place::forget;
pub use queue::RefusedRun;
pub(crate) use queue::{Queue, clear_left};

/// That the runs of a mutation outlive the application, and how what they were given is written: under a name, as JSON, with a version. [`MutationPolicy::outbox`](crate::MutationPolicy::outbox) takes it.
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use telar_remote_core::{Changed, Mutate, MutationPolicy, Outbox, RunId, remote_cache};
/// # use std::convert::Infallible;
///
/// #[derive(Clone, Serialize, Deserialize)]
/// struct RenameTodo {
///     id: u32,
///     title: String,
/// }
///
/// impl Mutate for RenameTodo {
///     type Output = ();
///     type Error = Infallible;
///     # async fn send(self, _: RunId) -> Result<(), Infallible> { Ok(()) }
///     # fn changes(&self, _: Result<&(), &Infallible>, _: &mut Changed) {}
///
///     fn policy() -> MutationPolicy<Self> {
///         MutationPolicy::new().outbox(Outbox::named("rename-todo", 1))
///     }
/// }
///
/// // As the application starts, so what the last run left is sent.
/// remote_cache().resume::<RenameTodo>();
/// ```
pub struct Outbox<M: Mutate> {
    pub(crate) name: &'static str,
    pub(crate) version: u32,
    pub(crate) write: fn(&M) -> serde_json::Result<String>,
    read: fn(&str) -> serde_json::Result<M>,
    migrate: Option<fn(u32, &str) -> Option<M>>,
}

// Hand-written, because `#[derive]` would bound these on `M`, which names what is written.
impl<M: Mutate> Clone for Outbox<M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M: Mutate> Copy for Outbox<M> {}

impl<M: Mutate> fmt::Debug for Outbox<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Outbox")
            .field("name", &self.name)
            .field("version", &self.version)
            .finish()
    }
}

impl<M: Mutate> Outbox<M> {
    /// Written as `name`, which no other mutation of the application is, in the form `version`. Raise the version when what is given to a run is written as something else, and say how the one before is [read](Self::migrate).
    pub const fn named(name: &'static str, version: u32) -> Self
    where
        M: Serialize + DeserializeOwned,
    {
        Self {
            name,
            version,
            write: |input| serde_json::to_string(input),
            read: |text| serde_json::from_str(text),
            migrate: None,
        }
    }

    /// Reads what an earlier version of the application wrote: `read` is handed the version it was written as and its JSON. What it answers `None` for is not sent, and is listed among [those refused](crate::RemoteCache::refused_runs), as every other version is with no such function.
    pub const fn migrate(self, read: fn(u32, &str) -> Option<M>) -> Self {
        Self {
            migrate: Some(read),
            ..self
        }
    }

    /// What a run was given, from what was written of it.
    pub(crate) fn read(&self, version: u32, text: &str) -> Option<M> {
        if version != self.version {
            return self.migrate.and_then(|migrate| migrate(version, text));
        }
        (self.read)(text)
            .inspect_err(|error| {
                tracing::warn!(
                    "a run of {} that was written down cannot be read: {error}",
                    type_name::<M>()
                )
            })
            .ok()
    }
}

#[cfg(test)]
#[path = "outbox.test.rs"]
mod tests;
