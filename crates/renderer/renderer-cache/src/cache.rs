//! The bounded LRU every renderer cache is an instance of.

use std::cell::Cell;
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;
use std::ops::Deref;
use std::time::Duration;
use web_time::Instant;

use clru::{CLruCache, CLruCacheConfig, WeightScale};
use rustc_hash::{FxBuildHasher, FxHasher};

use crate::Policy;

/// How many offered-once keys the admission table remembers while waiting to see whether anything asks again. Keys are stored as one `u64` each, so the whole table is a few tens of KB; past it the oldest are forgotten and their values simply pay admission again.
const ADMISSION_TABLE_ENTRIES: usize = 4096;

/// Floor on the gap between idle sweeps, so a cache with a short horizon does not walk itself on every access.
const MIN_SWEEP_INTERVAL: Duration = Duration::from_millis(100);

/// What one cache is holding, for a census something outside the renderer can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheStat {
    /// The label the cache was registered under in the census.
    pub name: &'static str,
    /// Resident weight, as the cache's weigh function counts it — bytes for every cache Telar builds.
    pub bytes: usize,
    /// How many values are resident, whatever each weighs.
    pub entries: usize,
    /// The ceiling `bytes` is measured against, so a reader can tell "full" from "growing".
    pub capacity: usize,
}

/// What [`Cache::get_or_build`] hands back: the resident value, or one the cache declined to keep.
pub enum Fetched<'a, V> {
    /// The cache kept the value, so a later frame finds it again.
    Cached(&'a V),
    /// The cache declined the value, so it is drawn this once and built again next time.
    Built(V),
}

impl<V> Deref for Fetched<'_, V> {
    type Target = V;

    fn deref(&self) -> &V {
        match self {
            Self::Cached(value) => value,
            Self::Built(value) => value,
        }
    }
}

/// A value and the moment it was last handed out.
///
/// LRU order alone cannot answer "has anything wanted this lately": it ranks entries against each other, so a cache that never fills keeps its coldest entry forever. In a shell that runs for days that is the difference between a bounded cache and one holding a folder name read twice last Tuesday.
///
/// `Cell` because a weight-budgeted cache cannot hand out `&mut V` — mutating a value would change its weight behind the budget's back — so the timestamp has to be writable through a shared reference.
struct Tracked<V> {
    value: V,
    last_used: Cell<Instant>,
}

struct Scale<V> {
    weigh: fn(&V) -> usize,
}

impl<K, V> WeightScale<K, Tracked<V>> for Scale<V> {
    fn weight(&self, _key: &K, value: &Tracked<V>) -> usize {
        (self.weigh)(&value.value).max(1)
    }
}

fn key_hash<K: Hash>(key: &K) -> u64 {
    let mut hasher = FxHasher::default();
    key.hash(&mut hasher);
    hasher.finish()
}

/// The one cache every Telar renderer backend draws from: a weight-budgeted LRU that also evicts by idle age and can require a second sighting before it keeps anything.
///
/// One type rather than one per backend because the backends had drifted into opposite policies for the same content — the GPU side evicting by frame age with no size cap at all, the CPU side by byte budget with no notion of age — and because four of the GPU caches were hand-rolled reimplementations of the same map-plus-eviction-queue, each with its own handling of entries re-touched since they were queued. What varies between caches is the [`Policy`] and how a value is weighed, which is why both are arguments rather than types.
///
/// The budget is honored to within one byte per resident entry: the underlying `clru` counts entry *count* alongside weight when deciding whether a value fits. On the smallest budget here that is a fraction of a percent, and it errs toward holding less than asked rather than more.
pub struct Cache<K, V> {
    entries: CLruCache<K, Tracked<V>, FxBuildHasher, Scale<V>>,
    admission: Option<CLruCache<u64, (), FxBuildHasher>>,
    idle: Option<Duration>,
    sweep_interval: Duration,
    last_sweep: Instant,
}

impl<K: Eq + Hash, V> Cache<K, V> {
    /// Builds a cache bounded by `policy`, sizing entries with `weigh`.
    ///
    /// `weigh` is a function rather than a trait implementation so a cache can weigh a foreign type — a `Pixmap`, a GPU texture — without a newtype standing in the way, and so the four weight-scale structs this replaced collapse into four one-line closures at their construction sites.
    pub fn new(policy: Policy, weigh: fn(&V) -> usize) -> Self {
        let capacity = NonZeroUsize::new(policy.capacity.max(1)).unwrap();
        let entries = CLruCache::with_config(
            CLruCacheConfig::new(capacity)
                .with_hasher(FxBuildHasher)
                .with_scale(Scale { weigh }),
        );
        let admission = policy.admit_on_second_use.then(|| {
            CLruCache::with_hasher(
                NonZeroUsize::new(ADMISSION_TABLE_ENTRIES).unwrap(),
                FxBuildHasher,
            )
        });
        Self {
            entries,
            admission,
            idle: policy.idle,
            sweep_interval: policy.idle.map_or(MIN_SWEEP_INTERVAL, |idle| {
                (idle / 4).max(MIN_SWEEP_INTERVAL)
            }),
            last_sweep: Instant::now(),
        }
    }

    /// The resident value for `key`, counting the lookup as a use that keeps it from going idle.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.sweep_if_due();
        self.touch(key)
    }

    /// Sweeps once and always returns the value to draw, kept or not; checking for the key and then calling [`get`](Self::get) races the sweep inside `get`.
    pub fn get_or_build(
        &mut self,
        key: K,
        build: impl FnOnce() -> Option<V>,
    ) -> Option<Fetched<'_, V>>
    where
        K: Clone,
    {
        self.sweep_if_due();
        if self.entries.peek(&key).is_some() {
            return self.touch(&key).map(Fetched::Cached);
        }
        let value = build()?;
        match self.offer(key.clone(), value) {
            Ok(()) => self.touch(&key).map(Fetched::Cached),
            Err(value) => Some(Fetched::Built(value)),
        }
    }

    fn touch(&mut self, key: &K) -> Option<&V> {
        let entry = self.entries.get(key)?;
        entry.last_used.set(Instant::now());
        Some(&entry.value)
    }

    /// Offers `value` to the cache, returning whether it was kept.
    ///
    /// `false` means either that admission held it back — the first sighting of a key under [`Policy::admit_on_second_use`] — or that the value alone weighs more than the whole budget. Callers get the value they were going to draw either way; only whether a later frame finds it again is at stake.
    pub fn insert(&mut self, key: K, value: V) -> bool {
        self.sweep_if_due();
        self.offer(key, value).is_ok()
    }

    fn offer(&mut self, key: K, value: V) -> Result<(), V> {
        if let Some(admission) = &mut self.admission {
            let hash = key_hash(&key);
            if admission.pop(&hash).is_none() {
                admission.put(hash, ());
                return Err(value);
            }
        }
        self.entries
            .put_with_weight(
                key,
                Tracked {
                    value,
                    last_used: Cell::new(Instant::now()),
                },
            )
            .map(|_| ())
            .map_err(|(_, rejected)| rejected.value)
    }

    /// Takes `key` out of the cache and hands its value back, if it was resident.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.entries.pop(key).map(|entry| entry.value)
    }

    /// The keys of what is resident, the one asked for last first, which counts as a use of none of them.
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|(key, _)| key)
    }

    /// Drops every resident entry and forgets which keys admission has seen once.
    pub fn clear(&mut self) {
        self.entries.clear();
        if let Some(admission) = &mut self.admission {
            admission.clear();
        }
    }

    /// Drops everything nothing has asked for within the policy's idle horizon, regardless of when the last sweep ran. Accessing the cache sweeps on its own schedule; call this to reclaim at a moment the cache cannot see, such as a surface being hidden or a process going idle with no frames left to draw.
    pub fn sweep(&mut self) {
        let Some(idle) = self.idle else {
            return;
        };
        self.last_sweep = Instant::now();
        let now = Instant::now();
        self.entries
            .retain(|_, entry| now.saturating_duration_since(entry.last_used.get()) < idle);
    }

    /// How many entries are resident.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing is resident.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// What the resident entries weigh, as the cache's weigh function counts them.
    pub fn weight(&self) -> usize {
        self.entries.weight()
    }

    /// The ceiling [`weight`](Self::weight) is held under, from the policy this cache was built with.
    pub fn capacity(&self) -> usize {
        self.entries.capacity()
    }

    /// What this cache is holding, labeled `name`.
    pub fn stat(&self, name: &'static str) -> CacheStat {
        CacheStat {
            name,
            bytes: self.weight(),
            entries: self.len(),
            capacity: self.capacity(),
        }
    }

    /// Raises the budget to `capacity`, leaving it alone if it is already at least that large.
    ///
    /// Grows only, because a surface-derived budget has to serve every surface sharing the cache: one that shrank to whichever surface drew last would evict, on a bar's frame, what a full-screen window still needs.
    pub fn grow_to(&mut self, capacity: usize) {
        if capacity > self.entries.capacity() {
            self.entries
                .resize(NonZeroUsize::new(capacity.max(1)).unwrap());
        }
    }

    fn sweep_if_due(&mut self) {
        if self.idle.is_some() && self.last_sweep.elapsed() >= self.sweep_interval {
            self.sweep();
        }
    }
}

#[cfg(test)]
#[path = "cache.test.rs"]
mod tests;
