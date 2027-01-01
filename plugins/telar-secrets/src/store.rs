//! Where secrets are kept: the store of the system, or the one that stands in for it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use telar::AppId;

use crate::work::Queue;
use crate::{SecretBytes, SecretError, system};

/// Somewhere secrets are kept, each under its key, for one application. Every call is made on a worker thread, which it may block for as long as the person takes to answer, and no two are made at once.
///
/// The system's own is in place unless [`set_secret_store`] puts another there. Write one to keep secrets somewhere else, or to have a test see a refusal:
///
/// ```
/// use std::sync::Arc;
/// use telar_secrets::{SecretBytes, SecretError, SecretStore, set_secret_store};
///
/// struct Locked;
///
/// impl SecretStore for Locked {
///     fn name(&self) -> String {
///         "a store nobody opens".to_owned()
///     }
///
///     fn read(&self, _key: &str) -> Result<SecretBytes, SecretError> {
///         Err(SecretError::Refused)
///     }
///
///     fn keep(&self, _key: &str, _secret: &SecretBytes) -> Result<(), SecretError> {
///         Err(SecretError::Refused)
///     }
///
///     fn forget(&self, _key: &str) -> Result<(), SecretError> {
///         Err(SecretError::Refused)
///     }
/// }
///
/// set_secret_store(Arc::new(Locked));
/// ```
pub trait SecretStore: Send + Sync + 'static {
    /// What the devtools call it.
    fn name(&self) -> String;

    /// What is kept under `key`, or [`SecretError::NothingKept`].
    fn read(&self, key: &str) -> Result<SecretBytes, SecretError>;

    /// Keeps `secret` under `key`, in place of what was there.
    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError>;

    /// Forgets what is under `key`. Nothing there is no error.
    fn forget(&self, key: &str) -> Result<(), SecretError>;
}

/// A store that holds secrets for as long as the run lasts: where tests and previews keep theirs, and what an application may put in place, having said so, where the system has no store.
#[derive(Default)]
pub struct MemorySecrets {
    kept: Mutex<HashMap<String, SecretBytes>>,
}

impl MemorySecrets {
    fn kept(&self) -> MutexGuard<'_, HashMap<String, SecretBytes>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SecretStore for MemorySecrets {
    fn name(&self) -> String {
        "memory, until the run ends".to_owned()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        let kept = self.kept().get(key).cloned();
        kept.ok_or(SecretError::NothingKept)
    }

    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
        self.kept().insert(key.to_owned(), secret.clone());
        Ok(())
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        self.kept().remove(key);
        Ok(())
    }
}

/// A store and the work waiting for it.
pub(crate) struct Opened {
    pub(crate) store: Arc<dyn SecretStore>,
    pub(crate) queue: Arc<Queue>,
}

impl Opened {
    fn new(store: Arc<dyn SecretStore>) -> Arc<Self> {
        Arc::new(Self {
            store,
            queue: Arc::default(),
        })
    }
}

/// The store of a run that is to reach nothing of the system's.
struct RunStore(Arc<Opened>);

impl Default for RunStore {
    fn default() -> Self {
        Self(Opened::new(Arc::new(MemorySecrets::default())))
    }
}

telar::dropless_thread_local! {
    static CHOSEN: released Option<Arc<Opened>> = const { None };
    static OF_SYSTEM: released Option<(AppId, Arc<Opened>)> = const { None };
}

/// Keeps every secret asked for from now on in `store`, in place of the system's. It holds for the thread it is called on, the application's.
pub fn set_secret_store(store: Arc<dyn SecretStore>) {
    let before = CHOSEN.with(|chosen| chosen.replace(Some(Opened::new(store))));
    drop(before);
}

pub(crate) fn in_force() -> Arc<Opened> {
    if let Some(chosen) = CHOSEN.with(|chosen| chosen.borrow().clone()) {
        return chosen;
    }
    let Some(id) = telar::paths::system_id() else {
        if telar::paths::name().is_none() {
            tracing::warn!(
                "no application is running, so a secret asked for now is kept in memory and not by the system"
            );
        }
        return Arc::clone(&telar::run_memory::<RunStore>().0);
    };
    let known = OF_SYSTEM.with(|system| system.borrow().clone());
    match known {
        Some((of, opened)) if of == id => opened,
        _ => {
            if id.is_placeholder() {
                tracing::warn!(
                    "this application names no id of its own, so its secrets go under `{id}` and are left behind once it names one: set `app_id` under `[telar]` in its `telar.toml` before it keeps any"
                );
            }
            let opened = Opened::new(system::store(&id));
            OF_SYSTEM.with(|system| system.replace(Some((id, Arc::clone(&opened)))));
            opened
        }
    }
}

#[cfg(test)]
#[path = "store.test.rs"]
mod tests;
