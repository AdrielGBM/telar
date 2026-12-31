//! [`Records`]: what a cache leaves for the next run of the application, one record of a store of bytes to an entry.

use std::any::type_name;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use reactive_core::{spawn_future, wall_now};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(target_arch = "wasm32")]
use web_time::{SystemTime, UNIX_EPOCH};

use crate::cache::Leaves;
use crate::family::{Held, Home, Lasting};
use crate::{ByteStore, Fetch, Keep, LocalFuture, MemoryCache, RemoteCache, StoreKey};

/// The kind every record is under.
const KIND: &str = "remote";

reactive_core::dropless_thread_local! {
    /// Where the application's caches leave what they hold, once the runner has said where its files go.
    static IN_FILES: released Option<Rc<dyn ByteStore>> = const { None };
    /// Where they do until then, and where nothing is a file's, as in a test.
    static IN_MEMORY: released Option<Rc<dyn ByteStore>> = const { None };
}

/// Lets go of what was left in memory, so what runs next on the thread finds nothing.
pub(crate) fn forget() {
    let forgotten = IN_MEMORY.with(|store| store.borrow_mut().take());
    drop(forgotten);
}

fn in_memory() -> Rc<dyn ByteStore> {
    IN_MEMORY.with(|store| {
        let mut store = store.borrow_mut();
        Rc::clone(store.get_or_insert_with(|| Rc::new(MemoryCache::default())))
    })
}

fn in_files() -> Rc<dyn ByteStore> {
    let known = IN_FILES.with(|store| store.borrow().clone());
    known.or_else(open).unwrap_or_else(in_memory)
}

/// The application's own files, or `None` where it has none.
fn open() -> Option<Rc<dyn ByteStore>> {
    #[cfg(not(target_arch = "wasm32"))]
    let store = crate::DiskCache::new(services_core::app_paths::cache()?.join("remote"));
    #[cfg(target_arch = "wasm32")]
    let store = crate::BrowserCache::new(format!("{}-remote", services_core::app_paths::name()?));
    let store: Rc<dyn ByteStore> = Rc::new(store);
    IN_FILES.with(|known| known.replace(Some(Rc::clone(&store))));
    Some(store)
}

/// One entry, as another run finds it. Its key is the record's name.
#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    /// When it arrived, in milliseconds since 1970.
    at: u64,
    /// Whether it was to be asked for again whatever its age.
    is_outdated: bool,
    data: String,
}

/// The records of one cache.
pub(crate) struct Records {
    home: Home,
    leaves: Leaves,
    /// Those of a cache apart from every other.
    own: OnceCell<Rc<dyn ByteStore>>,
    /// Every record written since they were last cleared, with which write was its last.
    written: RefCell<FxHashMap<String, u64>>,
    writes: Cell<u64>,
    clears: Cell<u64>,
}

impl Records {
    pub(crate) fn new(home: Home, leaves: Leaves) -> Rc<Self> {
        Rc::new(Self {
            home,
            leaves,
            own: OnceCell::new(),
            written: RefCell::default(),
            writes: Cell::new(0),
            clears: Cell::new(0),
        })
    }

    fn store(&self) -> Rc<dyn ByteStore> {
        match self.leaves {
            Leaves::InFiles => in_files(),
            Leaves::InMemory => in_memory(),
            Leaves::Nothing => {
                let own = self.own.get_or_init(|| Rc::new(MemoryCache::default()));
                Rc::clone(own)
            }
        }
    }

    /// Runs `work` as a task of the cache. The store is asked for as it is first polled, since an application may use its cache before the runner says where its files go.
    fn spawn<Work: Future<Output = ()> + 'static>(
        self: &Rc<Self>,
        work: impl FnOnce(Rc<Self>, Rc<dyn ByteStore>) -> Work + 'static,
    ) {
        let records = Rc::clone(self);
        self.home.enter(|| {
            let work = async move {
                let store = records.store();
                work(records, store).await;
            };
            spawn_future(work, |()| {}).named("telar::remote::Keep")
        });
    }

    fn write(self: &Rc<Self>, name: String, record: &Record) {
        let Ok(bytes) = serde_json::to_vec(record) else {
            return;
        };
        self.writes.set(self.writes.get() + 1);
        self.written
            .borrow_mut()
            .insert(name.clone(), self.writes.get());
        self.spawn(move |_, store| async move {
            store.write(&StoreKey::new(KIND, name), bytes).await;
        });
    }

    fn remove(self: &Rc<Self>, name: String) {
        self.written.borrow_mut().remove(&name);
        self.spawn(move |_, store| async move {
            store.remove(&StoreKey::new(KIND, name)).await;
        });
    }

    /// What to compare later to tell whether `name` was written again, or everything cleared.
    fn stand_of(&self, name: &str) -> (Option<u64>, u64) {
        let last = self.written.borrow().get(name).copied();
        (last, self.clears.get())
    }

    /// Removes every record there is, whichever resource and whichever run left it.
    pub(crate) fn clear(self: &Rc<Self>) {
        self.clears.set(self.clears.get() + 1);
        let written = self.written.take();
        // First, since one still on its way to the store is not among those it lists.
        for name in written.keys() {
            self.remove(name.clone());
        }
        self.spawn(move |records, store| async move {
            for key in store.keys(KIND).await {
                if !records.written.borrow().contains_key(&key.name) {
                    store.remove(&key).await;
                }
            }
        });
    }
}

type Chosen<K> = Rc<dyn Fn(&K) -> bool>;

/// What the entries of one resource leave, and find.
pub(crate) struct Left<K: Fetch>(Rc<Inner<K>>);

struct Inner<K: Fetch> {
    keep: Keep<K>,
    max_age: Duration,
    records: Rc<Records>,
    cache: RemoteCache,
    /// What was said to be out of date and has yet to be written down, each with how many records were written by then.
    outdated: RefCell<Vec<(Chosen<K>, u64)>>,
    is_sweeping: Cell<bool>,
}

fn since_epoch(time: SystemTime) -> Duration {
    time.duration_since(UNIX_EPOCH).unwrap_or_default()
}

impl<K: Fetch> Left<K> {
    /// What `keep` leaves among `records`, `None` for a resource that leaves nothing.
    pub(crate) fn of(keep: Keep<K>, records: Rc<Records>, cache: RemoteCache) -> Option<Self> {
        let max_age = keep.across_runs?;
        Some(Self(Rc::new(Inner {
            keep,
            max_age,
            records,
            cache,
            outdated: RefCell::default(),
            is_sweeping: Cell::new(false),
        })))
    }
}

impl<K: Fetch> Inner<K> {
    fn warn(&self, what: &str, error: &serde_json::Error) {
        tracing::warn!(
            "what is held of {} cannot be {what}, so it is asked for again: {error}",
            type_name::<K>()
        );
    }

    fn name_of(&self, key: &K) -> Option<String> {
        let key = (self.keep.write_key)(key)
            .inspect_err(|error| self.warn("written down", error))
            .ok()?;
        Some(format!("{} {key}", self.keep.name))
    }

    /// The key a record is of, `None` for that of another resource.
    fn key_of(&self, name: &str) -> Option<K> {
        let key = name.strip_prefix(self.keep.name)?.strip_prefix(' ')?;
        (self.keep.read_key)(key).ok()
    }

    /// What `bytes` say of `key`, `None` for what is too old, of another version or no record at all.
    fn read(&self, key: &K, bytes: &[u8]) -> Option<Held<K, K::Data>> {
        let unread = |error: &serde_json::Error| self.warn("read", error);
        let record: Record = serde_json::from_slice(bytes).inspect_err(unread).ok()?;
        let (now, at) = (since_epoch(wall_now()), Duration::from_millis(record.at));
        let age = now.saturating_sub(at);
        if record.version != self.keep.version || age > self.max_age {
            return None;
        }
        let data = (self.keep.read_data)(&record.data)
            .inspect_err(unread)
            .ok()?;
        let is_said_to_be = self.outdated.borrow().iter().any(|(chosen, _)| chosen(key));
        Some(Held {
            key: key.clone(),
            data: data.into(),
            age,
            // One from a time that has yet to come says that the clock was moved, and nothing of its age.
            is_outdated: record.is_outdated || at > now || is_said_to_be,
        })
    }

    /// Writes down that what was said to be out of date is, a pass over the records for all that was said meanwhile.
    async fn sweep(&self, store: &dyn ByteStore) {
        loop {
            let said = self.outdated.borrow().clone();
            if said.is_empty() {
                break;
            }
            for name in store.keys(KIND).await.into_iter().map(|key| key.name) {
                let Some(key) = self.key_of(&name) else {
                    continue;
                };
                let written = self.records.stand_of(&name).0.unwrap_or(0);
                if said
                    .iter()
                    .any(|(chosen, by)| written <= *by && chosen(&key))
                {
                    self.outdate_record(store, name).await;
                }
            }
            self.outdated
                .borrow_mut()
                .retain(|(chosen, _)| !said.iter().any(|(done, _)| Rc::ptr_eq(done, chosen)));
        }
        self.is_sweeping.set(false);
    }

    async fn outdate_record(&self, store: &dyn ByteStore, name: String) {
        let before = self.records.stand_of(&name);
        let key = StoreKey::new(KIND, name);
        let Some(bytes) = store.read(&key).await else {
            return;
        };
        let Ok(mut record) = serde_json::from_slice::<Record>(&bytes) else {
            return;
        };
        let is_as_it_was = self.records.stand_of(&key.name) == before;
        if !is_as_it_was || std::mem::replace(&mut record.is_outdated, true) {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&record) {
            store.write(&key, bytes).await;
        }
    }
}

impl<K: Fetch> Lasting<K, K::Data> for Left<K> {
    fn look_up(&self, key: &K) -> LocalFuture<Option<Held<K, K::Data>>> {
        let (left, key) = (Rc::clone(&self.0), key.clone());
        Box::pin(async move {
            let name = left.name_of(&key)?;
            let before = left.records.stand_of(&name);
            let store = left.records.store();
            let bytes = store.read(&StoreKey::new(KIND, name.clone())).await?;
            let found = left.read(&key, &bytes);
            if found.is_none() && left.records.stand_of(&name) == before {
                left.records.remove(name);
            }
            found
        })
    }

    fn keep(&self, held: Held<K, K::Data>) {
        let Some(name) = self.0.name_of(&held.key) else {
            return;
        };
        let data = (self.0.keep.write_data)(&held.data);
        let Ok(data) = data.inspect_err(|error| self.0.warn("written down", error)) else {
            return;
        };
        let at = since_epoch(wall_now()).saturating_sub(held.age);
        self.0.records.write(
            name,
            &Record {
                version: self.0.keep.version,
                at: at.as_millis().try_into().unwrap_or(u64::MAX),
                is_outdated: held.is_outdated,
                data,
            },
        );
    }

    fn outdate(&self, chosen: Chosen<K>) {
        let by = self.0.records.writes.get();
        self.0.outdated.borrow_mut().push((chosen, by));
        if self.0.is_sweeping.replace(true) {
            return;
        }
        let left = Rc::clone(&self.0);
        self.0
            .records
            .spawn(move |_, store| async move { left.sweep(&*store).await });
    }

    fn forget(&self, key: &K) {
        if let Some(name) = self.0.name_of(key) {
            self.0.records.remove(name);
        }
    }

    fn found(&self, key: &K) {
        self.0.cache.redraft(key);
    }
}

#[cfg(test)]
#[path = "lasting.test.rs"]
mod tests;
