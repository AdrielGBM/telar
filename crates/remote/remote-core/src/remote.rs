//! [`remote`]: reading a resource from a component.

use std::cell::{Cell, RefCell};
use std::panic::Location;
use std::rc::Rc;

use reactive_core::{Memo, RwSignal, memo};

use crate::family::Observed;
use crate::pages::Wants;
use crate::{Activity, Fetch, RemoteState, remote_cache};

type Read<K> = Observed<K, <K as Fetch>::Data, <K as Fetch>::Error>;

/// A resource read by the component that made this, which is what keeps it asked for: it is given up on as the component goes, unless something else reads it.
pub struct Remote<K: Fetch> {
    read: Memo<Option<Read<K>>>,
    /// How many times what is held of its kind was let go of.
    clears: RwSignal<u64>,
    /// The data of the key before while the one read now loads, for a handle that shows it.
    previous: Option<Memo<Option<Rc<K::Data>>>>,
}

// Hand-written, because `#[derive]` would demand them of `K`, which names what is read and never what the handle stores.
impl<K: Fetch> Clone for Remote<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Fetch> Copy for Remote<K> {}

/// Two handles are equal when one was copied from the other, whatever they read.
impl<K: Fetch> PartialEq for Remote<K> {
    fn eq(&self, other: &Self) -> bool {
        self.read == other.read && self.previous == other.previous
    }
}

impl<K: Fetch> Eq for Remote<K> {}

/// Reads the resource `key` names, and the one it names next whenever a signal it read changes. It is asked for now, unless what is held of it is fresh.
///
/// ```
/// use telar_remote_core::{Fetch, RemoteState, remote};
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
/// let page = reactive_core::signal(1);
/// let todos = remote(move || Todos { page: page.get() });
/// assert!(matches!(todos.get(), RemoteState::Loading));
/// ```
#[track_caller]
pub fn remote<K: Fetch>(key: impl Fn() -> K + 'static) -> Remote<K> {
    read(move || Some(key()), Location::caller())
}

/// [`remote`] for what may have nothing to ask for yet: while `key` answers `None` it asks for nothing and reads [`RemoteState::Idle`]. What waits for another resource, or for something to be chosen.
///
/// ```
/// # use std::convert::Infallible;
/// # use telar_remote_core::{Fetch, RemoteState, remote_when};
/// # #[derive(Clone, PartialEq, Eq, Hash)]
/// # struct Preview { file: String }
/// # impl Fetch for Preview {
/// #     type Data = String;
/// #     type Error = Infallible;
/// #     async fn fetch(self) -> Result<String, Infallible> { Ok(self.file) }
/// # }
/// let chosen = reactive_core::signal(None::<String>);
/// let preview = remote_when(move || chosen.get().map(|file| Preview { file }));
/// assert!(matches!(preview.get(), RemoteState::Idle));
/// ```
#[track_caller]
pub fn remote_when<K: Fetch>(key: impl Fn() -> Option<K> + 'static) -> Remote<K> {
    read(key, Location::caller())
}

pub(crate) fn read<K: Fetch>(
    key: impl Fn() -> Option<K> + 'static,
    at: &'static Location<'static>,
) -> Remote<K> {
    let family = remote_cache().family::<K>();
    let clears = family.clears();
    let key = memo(key);
    let read = memo(move || {
        let key = key.get()?;
        Some(family.observe(key, at))
    });
    Remote {
        read,
        clears,
        previous: None,
    }
}

/// What there is to show of what `read` observes, following it.
#[track_caller]
fn state_of<K: Fetch>(read: &Option<Read<K>>) -> RemoteState<Rc<K::Data>, K::Error> {
    match read {
        Some(read) => read.state().get(),
        None => RemoteState::Idle,
    }
}

impl<K: Fetch> Remote<K> {
    /// Shows the data of the key it read last while the next one loads, for a table that changes page or a list that is filtered. [`is_previous`](Self::is_previous) says when that is what is shown.
    ///
    /// Leave it out where the key says whose data it is: a person would be shown under the name of another. Nothing is shown of a key from before the cache was [cleared](crate::RemoteCache::clear), nor from before there was nothing to ask for.
    ///
    /// ```
    /// # use std::convert::Infallible;
    /// # use telar_remote_core::{Fetch, remote};
    /// # #[derive(Clone, PartialEq, Eq, Hash)]
    /// # struct Todos { page: u32 }
    /// # impl Fetch for Todos {
    /// #     type Data = Vec<String>;
    /// #     type Error = Infallible;
    /// #     async fn fetch(self) -> Result<Vec<String>, Infallible> { Ok(Vec::new()) }
    /// # }
    /// let page = reactive_core::signal(1);
    /// let todos = remote(move || Todos { page: page.get() }).keep_previous();
    /// ```
    #[track_caller]
    pub fn keep_previous(self) -> Self {
        let (read, clears) = (self.read, self.clears);
        let last = RefCell::new(None);
        let clears_seen = Cell::new(clears.peek());
        let previous = memo(move || {
            if clears_seen.replace(clears.get()) != clears.peek() {
                last.take();
            }
            match read.with(state_of) {
                RemoteState::Ready(data) => {
                    last.replace(Some(data));
                    None
                }
                RemoteState::Loading => last.borrow().clone(),
                RemoteState::Failed(_) => None,
                RemoteState::Idle => {
                    last.take();
                    None
                }
            }
        });
        Self {
            previous: Some(previous),
            ..self
        }
    }

    /// Whether what is shown is of the key before while the one read now loads, following it. Only for one told to [`keep_previous`](Self::keep_previous).
    #[track_caller]
    pub fn is_previous(&self) -> bool {
        self.previous
            .is_some_and(|previous| previous.with(Option::is_some))
    }

    /// What there is to show, following it. A refresh does not wake whoever reads this until it brings something different.
    #[track_caller]
    pub fn get(&self) -> RemoteState<Rc<K::Data>, K::Error> {
        match self.previous.and_then(|previous| previous.get()) {
            Some(data) => RemoteState::Ready(data),
            None => self.read.with(state_of),
        }
    }

    /// [`get`](Self::get) without following it, for an event handler.
    #[track_caller]
    pub fn peek(&self) -> RemoteState<Rc<K::Data>, K::Error> {
        match self.previous.and_then(|previous| previous.peek()) {
            Some(data) => RemoteState::Ready(data),
            None => self.read.peek_with(|read| match read {
                Some(read) => read.state().peek(),
                None => RemoteState::Idle,
            }),
        }
    }

    /// The data alone, `None` until it arrives. Follows it as [`get`](Self::get) does.
    #[track_caller]
    pub fn data(&self) -> Option<Rc<K::Data>> {
        self.get().into_ready()
    }

    /// Whether it is being asked for, following it.
    #[track_caller]
    pub fn activity(&self) -> Activity {
        self.read.with(|read| match read {
            Some(read) => read.activity().get(),
            None => Activity::Idle,
        })
    }

    /// Why the last refresh failed, while the data from before it is still shown; `None` once one succeeds. With nothing to show, the error is in [`RemoteState::Failed`] instead. Follows it.
    #[track_caller]
    pub fn refresh_error(&self) -> Option<K::Error> {
        self.read
            .with(|read| read.as_ref().and_then(|read| read.refresh_error().get()))
    }

    /// Whether `is_so` of the data of the key read now, following it.
    #[track_caller]
    pub(crate) fn is_held(&self, is_so: impl FnOnce(&K::Data) -> bool) -> bool {
        let held = self.read.with(state_of).into_ready();
        held.is_some_and(|data| is_so(&data))
    }

    /// Asks for more at the `end` of what is held, if `has_more` of it.
    #[track_caller]
    pub(crate) fn extend(
        &self,
        has_more: impl FnOnce(&K::Data) -> bool,
        end: impl FnOnce(Wants) -> RwSignal<bool>,
    ) {
        self.read.peek_with(|read| {
            if let Some(read) = read
                && let RemoteState::Ready(data) = read.state().peek()
                && has_more(&data)
            {
                read.extend(end);
            }
        });
    }

    /// Whether more is wanted at the `end` of what is held, following it.
    #[track_caller]
    pub(crate) fn is_wanted(&self, end: impl FnOnce(Wants) -> RwSignal<bool>) -> bool {
        self.read
            .with(|read| read.as_ref().is_some_and(|read| end(read.wants()).get()))
    }

    /// Asks for it now, fresh or not, without waiting for a retry that is due later. Joins a request already on its way.
    #[track_caller]
    pub fn refresh(&self) {
        self.read.peek_with(|read| {
            if let Some(read) = read {
                read.refresh();
            }
        });
    }
}

#[cfg(test)]
#[path = "remote.test.rs"]
mod tests;
