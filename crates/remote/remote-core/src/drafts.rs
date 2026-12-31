//! [`Drafts`]: what a write shows before the server answers.

#[cfg(feature = "storage")]
use std::any::Any;
use std::rc::Rc;

use crate::family::Edit;
use crate::{Fetch, RemoteCache};

/// What [`Mutate::draft`](crate::Mutate::draft) edits of the data held, so that a write is seen at once.
///
/// An edit is never undone from a copy of what was there. The cache keeps what the server last said and, over it, the edits of the writes that have yet to end, in the order they were run, and shows the first with the rest made to it. A write that is refused takes its own edit away and leaves the others; one that is accepted leaves it there until what the server holds has been asked for again. So an edit runs many times, over data that may have moved since: it says what to do and not what to end up with, and looks a row up by its id and never by its place.
///
/// Only data that is held is edited. What is still being asked for is left to arrive, and is asked for again once the write has ended.
pub struct Drafts {
    pub(crate) made: Vec<Box<dyn Draft>>,
}

/// The edits one write makes to the keys of one type.
pub(crate) trait Draft {
    /// Shows it.
    fn make(&self, cache: RemoteCache, run: u64);
    #[cfg(feature = "storage")]
    /// Shows it on `key` alone, if that is one of those it edits.
    fn make_on(&self, cache: RemoteCache, run: u64, key: &dyn Any);
    /// Takes it away, or leaves it until the data is asked for again if the write was accepted.
    fn settle(&self, cache: RemoteCache, run: u64, is_accepted: bool);
    /// Has the data nothing edits any more asked for again.
    fn resume(&self, cache: RemoteCache);
}

struct Edited<K: Fetch> {
    chosen: Rc<dyn Fn(&K) -> bool>,
    edit: Edit<K::Data>,
}

impl<K: Fetch> Draft for Edited<K> {
    fn make(&self, cache: RemoteCache, run: u64) {
        if let Some(family) = cache.found::<K>() {
            family.draft(&*self.chosen, run, &self.edit);
        }
    }

    #[cfg(feature = "storage")]
    fn make_on(&self, cache: RemoteCache, run: u64, key: &dyn Any) {
        if let Some(key) = key.downcast_ref::<K>()
            && let Some(family) = cache.found::<K>()
        {
            let chosen = |other: &K| other == key && (self.chosen)(other);
            family.draft(&chosen, run, &self.edit);
        }
    }

    fn settle(&self, cache: RemoteCache, run: u64, is_accepted: bool) {
        if let Some(family) = cache.known::<K>() {
            family.settle_draft(&self.chosen, run, is_accepted);
        }
    }

    fn resume(&self, cache: RemoteCache) {
        if let Some(family) = cache.found::<K>() {
            family.resume();
        }
    }
}

impl Drafts {
    /// Shows `key` with `edit` made to it.
    pub fn edit<K: Fetch<Data: Clone>>(&mut self, key: K, edit: impl Fn(&mut K::Data) + 'static) {
        self.edit_where(move |other: &K| *other == key, edit);
    }

    /// Shows every key of a type that `chosen` picks with `edit` made to it.
    pub fn edit_where<K: Fetch<Data: Clone>>(
        &mut self,
        chosen: impl Fn(&K) -> bool + 'static,
        edit: impl Fn(&mut K::Data) + 'static,
    ) {
        self.made.push(Box::new(Edited {
            chosen: Rc::new(chosen),
            edit: Edit::new(edit),
        }));
    }
}

#[cfg(test)]
#[path = "drafts.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "drafts.model.test.rs"]
mod model_tests;
