//! [`MemoryCache`]: bytes kept in the process, alone or in front of a slower store.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::future::ready;
use std::rc::Rc;

use renderer_cache::{Cache, CacheStat, Policy};

use super::{ByteStore, StoreKey};
use crate::LocalFuture;

const BUDGET_BYTES: usize = 8 * 1024 * 1024;

struct Records {
    held: RefCell<Cache<StoreKey, Vec<u8>>>,
    /// How many times something was written or let go of, so what a slower store reads meanwhile does not bring back what it replaced.
    changes: Cell<u64>,
}

impl Records {
    fn hold(&self, key: StoreKey, bytes: Vec<u8>) {
        let mut held = self.held.borrow_mut();
        // One it has no room for leaves what was there, which is no longer true.
        if !held.insert(key.clone(), bytes) {
            held.remove(&key);
        }
    }

    fn change(&self) {
        self.changes.set(self.changes.get() + 1);
    }
}

/// A [`ByteStore`] in memory, which holds up to a budget, 8 MiB by default, and lets go first of what was read longest ago. It works on every target and is gone with the process.
///
/// Put [over](Self::over) another store, it answers for what it holds and asks that one for the rest:
///
/// ```no_run
/// # #[cfg(not(target_arch = "wasm32"))] {
/// use telar_remote_core::{DiskCache, MemoryCache};
///
/// let icons = MemoryCache::default().over(DiskCache::new("/home/ana/.cache/notes/icons"));
/// # }
/// ```
///
/// The budget counts the bytes as they arrived: an encoded picture, not its pixels.
pub struct MemoryCache {
    records: Rc<Records>,
    under: Option<Rc<dyn ByteStore>>,
}

impl MemoryCache {
    /// A cache of at most `budget` bytes.
    pub fn new(budget: usize) -> Self {
        Self::with_policy(Policy::new(budget))
    }

    /// A cache bounded by `policy`, which may also let go of what nobody read for a while, or keep only what is offered twice.
    pub fn with_policy(policy: Policy) -> Self {
        Self {
            records: Rc::new(Records {
                held: RefCell::new(Cache::new(policy, Vec::len)),
                changes: Cell::new(0),
            }),
            under: None,
        }
    }

    /// Puts it in front of `store`: what is read from there is held here too, and what is written or removed is in both.
    pub fn over(self, store: impl ByteStore) -> Self {
        Self {
            under: Some(Rc::new(store)),
            ..self
        }
    }

    /// How much it holds in memory.
    pub fn stat(&self) -> CacheStat {
        self.records.held.borrow().stat("bytes")
    }

    /// Lets go of everything it holds in memory, and of nothing in the store it is over.
    pub fn clear(&self) {
        self.records.change();
        self.records.held.borrow_mut().clear();
    }
}

impl Default for MemoryCache {
    fn default() -> Self {
        Self::new(BUDGET_BYTES)
    }
}

impl ByteStore for MemoryCache {
    fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>> {
        let held = self.records.held.borrow_mut().get(key).cloned();
        let Some(under) = self.under.as_ref().filter(|_| held.is_none()) else {
            return Box::pin(ready(held));
        };
        let (reading, records, key) = (under.read(key), Rc::clone(&self.records), key.clone());
        let changes = records.changes.get();
        Box::pin(async move {
            let bytes = reading.await?;
            if records.changes.get() == changes {
                records.hold(key, bytes.clone());
            }
            Some(bytes)
        })
    }

    fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()> {
        self.records.change();
        let Some(under) = &self.under else {
            self.records.hold(key.clone(), bytes);
            return Box::pin(ready(()));
        };
        self.records.hold(key.clone(), bytes.clone());
        under.write(key, bytes)
    }

    fn remove(&self, key: &StoreKey) -> LocalFuture<()> {
        self.records.change();
        self.records.held.borrow_mut().remove(key);
        match &self.under {
            Some(under) => under.remove(key),
            None => Box::pin(ready(())),
        }
    }

    fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>> {
        let held = self.records.held.borrow();
        let of_kind = held.keys().filter(|key| key.kind == kind).cloned();
        let Some(under) = &self.under else {
            return Box::pin(ready(of_kind.collect()));
        };
        let mut keys: BTreeSet<_> = of_kind.collect();
        let below = under.keys(kind);
        Box::pin(async move {
            keys.extend(below.await);
            keys.into_iter().collect()
        })
    }
}

#[cfg(test)]
#[path = "memory.test.rs"]
mod tests;
