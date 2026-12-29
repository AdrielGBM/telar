//! [`ByteStore`]: where bytes are kept once they arrived, so the next one who wants them asks nobody.

#[cfg(all(feature = "storage", target_arch = "wasm32"))]
mod browser;
#[cfg(all(feature = "storage", not(target_arch = "wasm32")))]
mod disk;
#[cfg(feature = "storage")]
mod memory;

use std::borrow::Cow;
use std::rc::Rc;

use crate::LocalFuture;

#[cfg(all(feature = "storage", target_arch = "wasm32"))]
pub use browser::BrowserCache;
#[cfg(all(feature = "storage", not(target_arch = "wasm32")))]
pub use disk::DiskCache;
#[cfg(feature = "storage")]
pub use memory::MemoryCache;

/// How much a [`DiskCache`] or a [`BrowserCache`] keeps unless it is given a budget of its own.
#[cfg(feature = "storage")]
const LASTING_BUDGET_BYTES: u64 = 64 * 1024 * 1024;

/// What a record of a [`ByteStore`] is kept under: what kind of thing it is, and which one of them.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StoreKey {
    /// What tells two things of one name apart, such as an icon and a photograph both called `logo`.
    pub kind: Cow<'static, str>,
    /// Which one of its kind.
    pub name: String,
}

impl StoreKey {
    /// The key of `name` among those of `kind`.
    pub fn new(kind: impl Into<Cow<'static, str>>, name: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
        }
    }
}

/// Where bytes are kept. Every answer is a future, so what keeps them may take its time, as a browser's storage does.
///
/// A store is a convenience, never the only copy: one that cannot read or write, on a full disk or in a private window, answers as if it held nothing, and says so once in the log rather than to whoever asked. Dropping a future before it is done may leave what it was asked undone.
///
/// Of what is written and removed under one key, the last call stands, whichever future is polled or done first: whoever hands two of them to tasks of their own need not wait for one before the other.
pub trait ByteStore: 'static {
    /// What is kept under `key`, if anything is.
    fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>>;

    /// Keeps `bytes` under `key`, in place of what was there.
    fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()>;

    /// Lets go of what is kept under `key`.
    fn remove(&self, key: &StoreKey) -> LocalFuture<()>;

    /// Every key of `kind` something is kept under, in no particular order.
    fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>>;
}

impl<Store: ByteStore + ?Sized> ByteStore for Rc<Store> {
    fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>> {
        (**self).read(key)
    }

    fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()> {
        (**self).write(key, bytes)
    }

    fn remove(&self, key: &StoreKey) -> LocalFuture<()> {
        (**self).remove(key)
    }

    fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>> {
        (**self).keys(kind)
    }
}

#[cfg(all(test, feature = "storage"))]
#[path = "store.test.rs"]
mod tests;
