//! [`Changed`]: what a write says of the data held.

use std::panic::Location;

use crate::{Fetch, RemoteCache};

/// What [`Mutate::changes`](crate::Mutate::changes) tells which of the data held a write leaves out of date. Everything it is told takes effect at once, so nothing is shown halfway.
pub struct Changed {
    pub(crate) cache: RemoteCache,
    pub(crate) at: &'static Location<'static>,
}

impl Changed {
    /// Every key of a type may no longer be true: what is read is asked for again now, and the rest when it is read.
    pub fn all<K: Fetch>(&mut self) {
        self.matching(|_: &K| true);
    }

    /// `key` may no longer be true.
    pub fn one<K: Fetch>(&mut self, key: K) {
        self.cache.invalidate(&key);
    }

    /// The keys of a type that `chosen` picks may no longer be true.
    pub fn matching<K: Fetch>(&mut self, chosen: impl Fn(&K) -> bool + 'static) {
        self.cache.invalidate_where(chosen);
    }

    /// `key` is now `data`, as the server just said, so it is not asked for.
    pub fn set<K: Fetch>(&mut self, key: K, data: K::Data) {
        self.cache.family::<K>().set(key, data, self.at);
    }

    /// `key` is no longer there. What is held of it is let go of, and asked for again if something still reads it.
    pub fn forget<K: Fetch>(&mut self, key: K) {
        if let Some(family) = self.cache.known::<K>() {
            family.clear_one(&key);
        }
    }
}
