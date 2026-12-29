//! [`Feed`]: what a resource that arrives by itself writes what it hears to.

use std::rc::Rc;

use crate::Fetch;
use crate::family::Edit;

/// What [`Fetch::follow`] tells the cache of what it hears about its key. A cheap handle: clones speak of the same data. One kept past the end of the future it was made for does nothing.
pub struct Feed<K: Fetch>(pub(crate) Channel<K::Data>);

/// How what is heard reaches an entry.
pub(crate) struct Channel<T> {
    pub(crate) edit: Rc<dyn Fn(Edit<T>)>,
    pub(crate) refresh: Rc<dyn Fn()>,
}

// Hand-written, because `#[derive]` would demand them of `T` and `K`, which name what is edited.
impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        Self {
            edit: Rc::clone(&self.edit),
            refresh: Rc::clone(&self.refresh),
        }
    }
}

impl<K: Fetch> Clone for Feed<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: Fetch> Feed<K> {
    /// Has the data with `edit` made to it be what the server holds.
    ///
    /// An edit heard while the data is being asked for is made again to what arrives, which may or may not hold it already, so it comes to the same made once or twice: it puts a row in where there is none with its id, and writes over the one there is. One heard while a write [shows its own](crate::Drafts) waits for the data that is asked for after it, so what somebody just wrote is not shown twice.
    pub fn edit(&self, edit: impl Fn(&mut K::Data) + 'static)
    where
        K::Data: Clone,
    {
        (self.0.edit)(Edit::new(edit));
    }

    /// Asks for the whole again, for what was heard without saying what is new.
    pub fn refresh(&self) {
        (self.0.refresh)();
    }
}

#[cfg(test)]
#[path = "feed.test.rs"]
mod tests;
