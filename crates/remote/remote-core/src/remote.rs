//! [`remote`]: reading a resource from a component.

use std::panic::Location;
use std::rc::Rc;

use reactive_core::{Memo, memo};

use crate::family::Observed;
use crate::{Activity, Fetch, RemoteState, remote_cache};

type Read<K> = Observed<K, <K as Fetch>::Data, <K as Fetch>::Error>;

/// A resource read by the component that made this, which is what keeps it asked for: it is given up on as the component goes, unless something else reads it.
pub struct Remote<K: Fetch>(Memo<Option<Read<K>>>);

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
        self.0 == other.0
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

fn read<K: Fetch>(
    key: impl Fn() -> Option<K> + 'static,
    at: &'static Location<'static>,
) -> Remote<K> {
    let family = remote_cache().family::<K>();
    let key = memo(key);
    Remote(memo(move || {
        let key = key.get()?;
        Some(family.observe(key, at))
    }))
}

impl<K: Fetch> Remote<K> {
    /// What there is to show, following it. A refresh does not wake whoever reads this until it brings something different.
    #[track_caller]
    pub fn get(&self) -> RemoteState<Rc<K::Data>, K::Error> {
        self.0.with(|read| match read {
            Some(read) => read.state().get(),
            None => RemoteState::Idle,
        })
    }

    /// [`get`](Self::get) without following it, for an event handler.
    #[track_caller]
    pub fn peek(&self) -> RemoteState<Rc<K::Data>, K::Error> {
        self.0.peek_with(|read| match read {
            Some(read) => read.state().peek(),
            None => RemoteState::Idle,
        })
    }

    /// The data alone, `None` until it arrives. Follows it as [`get`](Self::get) does.
    #[track_caller]
    pub fn data(&self) -> Option<Rc<K::Data>> {
        self.get().into_ready()
    }

    /// Whether it is being asked for, following it.
    #[track_caller]
    pub fn activity(&self) -> Activity {
        self.0.with(|read| match read {
            Some(read) => read.activity().get(),
            None => Activity::Idle,
        })
    }

    /// Why the last refresh failed, while the data from before it is still shown; `None` once one succeeds. With nothing to show, the error is in [`RemoteState::Failed`] instead. Follows it.
    #[track_caller]
    pub fn refresh_error(&self) -> Option<K::Error> {
        self.0
            .with(|read| read.as_ref().and_then(|read| read.refresh_error().get()))
    }

    /// Asks for it now, fresh or not, without waiting for a retry that is due later. Joins a request already on its way.
    #[track_caller]
    pub fn refresh(&self) {
        self.0.peek_with(|read| {
            if let Some(read) = read {
                read.refresh();
            }
        });
    }
}

#[cfg(test)]
#[path = "remote.test.rs"]
mod tests;
