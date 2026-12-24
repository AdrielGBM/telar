//! The reactive seam for assets that resolve later, and the transport-agnostic vocabulary — a key, an error, and the transport/cache/decoder roles — that an implementor assembles into one.
//!
//! [`AssetTransport`], [`AssetCache`] and [`AssetDecoder`] are three roles, not one: bytes in, bytes kept, bytes decoded, with no method to add anywhere for a format nobody asked for. [`AssetLoader`] assembles them into the `Loading` → `Ready`/`Failed` contract a widget reads. This crate ships no implementation of any of the three — `telar-dynamic` carries ours, and an application's own arrives through exactly the same door.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::panic::Location;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use reactive_core::{
    Emitter, OwnerId, ReadSignal, RwSignal, SurfaceHandle, Timer, accepts_tasks, batch,
    current_surface, detached, dispose_owner, enter_surface, owner_is_alive, root_scope, run_after,
    signal, spawn_stream, thread_clock_now, with_owner,
};

/// The lifecycle of an asynchronously-resolved asset. Kept inside a signal so a widget re-renders as the state advances from `Loading` to `Ready`/`Failed`.
#[derive(Clone, Debug)]
pub enum AssetState<T> {
    /// The asset has been requested and has not arrived.
    Loading,
    /// The asset arrived and decoded; holds the decoded handle.
    Ready(T),
    /// The asset could not be loaded or decoded.
    Failed(AssetError),
}

/// Two resolved states are the same asset when they hold the same `Arc` — identity, not contents. Comparing a decoded asset structurally would walk every path of every glyph to answer a question the pointer already answers, and answer it differently: two identical decodes of the same file are still two arrivals.
///
/// Only `Arc` payloads, which is what a decoder of a shared, heap-sized asset hands out. It exists so a `memo` can hold one, which is what lets a view `match` on an asset as it resolves.
impl<T> PartialEq for AssetState<std::sync::Arc<T>> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (AssetState::Loading, AssetState::Loading) => true,
            (AssetState::Failed(a), AssetState::Failed(b)) => a == b,
            (AssetState::Ready(a), AssetState::Ready(b)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// The `&'static` counterpart of the `Arc` impl above, for a payload that is leaked rather than reference-counted — a translation catalog, say. Same identity comparison, so it can live in a `memo` too.
impl<T> PartialEq for AssetState<&'static T> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (AssetState::Loading, AssetState::Loading) => true,
            (AssetState::Failed(a), AssetState::Failed(b)) => a == b,
            (AssetState::Ready(a), AssetState::Ready(b)) => std::ptr::eq(*a, *b),
            _ => false,
        }
    }
}

impl<T> AssetState<T> {
    /// Whether the asset has arrived and decoded.
    pub fn is_ready(&self) -> bool {
        matches!(self, AssetState::Ready(_))
    }

    /// The decoded asset, or `None` while it is loading or after it failed.
    pub fn as_ready(&self) -> Option<&T> {
        match self {
            AssetState::Ready(value) => Some(value),
            _ => None,
        }
    }

    /// The decoded asset by value, or `None` while it is loading or after it failed.
    pub fn into_ready(self) -> Option<T> {
        match self {
            AssetState::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// What names one asset across transport, cache and decoder: the id an application or `.rsx` file writes (`"mdi/home"`, `"en-US"`), plus which decoder resolves it.
///
/// `kind` is what keeps two different resources from colliding on the same id — an SVG `"logo"` and a bitmap `"logo"` are different assets, and a cache keyed on `id` alone would let one overwrite the other's file. It comes from [`AssetDecoder::kind`], so it is the loader's job to fill in, not the id's.
///
/// `id` is owned rather than borrowed: a transport's own retry queue, and a cache's own lookup, both outlive the single call that hands them a `&AssetKey`, so the key they keep has to be able to outlive it too.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetKey {
    /// Names the resource type, so ids of different types never collide; see [`AssetDecoder::kind`].
    pub kind: &'static str,
    /// Identifies the resource within its kind, such as a path or URL.
    pub id: String,
}

impl AssetKey {
    /// A key for the resource `id` of the given `kind`.
    pub fn new(kind: &'static str, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
        }
    }
}

/// Why an asset failed to resolve — the transport could not get the bytes, or the decoder could not make sense of them. Carries a message for logs and diagnostics, and whether asking again later could succeed: [`AssetLoader`] requests only a transient failure again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetError {
    message: String,
    transient: bool,
}

impl AssetError {
    /// A failure that answers the same way every time — a missing resource, bytes that do not decode — so the loader settles on it for good.
    pub fn permanent(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transient: false,
        }
    }

    /// A failure that may clear by itself — no network yet, a busy server — so the loader asks again after its backoff.
    pub fn transient(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transient: true,
        }
    }

    /// Whether the failure may clear by itself, so the loader asks again.
    pub fn is_transient(&self) -> bool {
        self.transient
    }

    /// The human-readable reason for the failure.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AssetError {}

/// Delivers the bytes a transport fetched, or why it could not. Boxed rather than typed as a future: a job queued on `reactive_core`'s task pool runs synchronously to completion on the web target (see [`AssetTransport`]), so there is no executor here to poll one.
pub type Reply = Box<dyn FnOnce(Result<Vec<u8>, AssetError>) + Send + 'static>;

/// Fetches the raw bytes behind an [`AssetKey`] — from disk, from the network, from a bundle — with no opinion on what they decode to. Dyn-safe on purpose: one transport is shared across every loader that reads through it, whatever each one decodes its bytes into.
pub trait AssetTransport: Send + Sync + 'static {
    /// Starts resolving `key` and calls `reply` exactly once with the result, from whatever thread ends up holding it.
    ///
    /// Runs inside a job on `reactive_core`'s task pool: a worker thread natively, but the browser's own event loop on the web target, where a job that blocks freezes the page. A transport that waits on the network or the disk has to reach it asynchronously there — starting the request and moving `reply` into its completion callback — rather than parking the calling thread.
    fn load(&self, key: &AssetKey, reply: Reply);
}

/// Keeps bytes already resolved once so a later request for the same [`AssetKey`] does not repeat the transport. Dyn-safe on purpose: one cache is shared across every transport that reads through it.
pub trait AssetCache: Send + Sync + 'static {
    /// The cached bytes for `key`, if any were kept.
    fn get(&self, key: &AssetKey) -> Option<Vec<u8>>;

    /// Keeps `bytes` under `key` for a later [`get`](Self::get). A cache is not obligated to call this on every write it is offered — a loader only reaches it once bytes have already decoded successfully, so nothing here needs to re-derive that a 404 page is not a valid asset.
    fn put(&self, key: &AssetKey, bytes: &[u8]);
}

/// Turns bytes into the handle a widget actually holds — an `Arc<SvgData>`, a `&'static Catalog` — for exactly one resource type.
///
/// Stored as `Arc<dyn AssetDecoder<Output = V>>`: fixing `Output` is what keeps the trait dyn-safe despite being generic over it. `kind` is a method rather than the associated const the shape might suggest, because an associated const has no vtable slot and blocks object safety outright — a `dyn AssetDecoder` could never report one.
pub trait AssetDecoder: Send + Sync + 'static {
    /// Names this resource type for cache namespacing ([`AssetKey::kind`]) and in error messages. Constant in practice — an implementor typically returns a literal — but expressed as a method so it can be read through the trait object the loader actually holds.
    fn kind(&self) -> &'static str;

    /// The decoded handle a widget holds onto, not the bytes it was made from: `Clone` because a signal hands out copies of it, `Send` because decoding happens off the UI thread.
    type Output: Clone + Send + 'static;

    /// Decodes the fetched `bytes` into the handle a widget holds, or says why they are not a valid asset.
    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError>;
}

/// How many requests an [`AssetLoader`] lets sit open against its transport before the rest wait in line.
const DEFAULT_MAX_IN_FLIGHT: usize = 1;

/// The state one [`AssetLoader`] shares with every request it has in flight, kept behind an `Rc` so a request's completion callback can reach back into it without having to keep the loader itself alive.
struct Inner<V: Clone + Send + 'static> {
    /// What the signals and the requests belong to: the loader's own, so neither goes with whoever asked first.
    owner: OwnerId,
    /// Where the loader was made, which is what its requests say started them.
    made_at: &'static Location<'static>,
    transport: Arc<dyn AssetTransport>,
    cache: Option<Arc<dyn AssetCache>>,
    decoder: Arc<dyn AssetDecoder<Output = V>>,
    states: RefCell<HashMap<String, Entry<V>>>,
    backoff: Cell<Backoff>,
    queue: RefCell<VecDeque<Waiting>>,
    in_flight: Cell<usize>,
    max_in_flight: Cell<usize>,
    /// Whether [`start_waiting`](Self::start_waiting) is at it further up the stack.
    starting: Cell<bool>,
}

/// An id waiting for a place, and the surface it was asked for in, where its work is handed over once it has one.
struct Waiting {
    id: String,
    asked_in: Option<SurfaceHandle>,
}

/// One request in flight, held by what hears its answer and so dropped however it ends: answered, unanswered, canceled or cut short by a panic. Its place then goes to the next in line, and an id left without an answer has failed, for now; neither where everything is being ended and it with the rest.
struct Request<V: Clone + Send + 'static> {
    loader: Rc<Inner<V>>,
    id: String,
    answered: Cell<bool>,
}

impl<V: Clone + Send + 'static> Request<V> {
    fn answer(&self, outcome: Result<V, AssetError>) {
        batch(|| {
            self.loader.settle(&self.id, outcome);
            self.answered.set(true);
        });
    }
}

impl<V: Clone + Send + 'static> Drop for Request<V> {
    fn drop(&mut self) {
        let loader = &self.loader;
        loader.in_flight.set(loader.in_flight.get() - 1);
        // The loader itself is going, and every signal and request of its with it.
        if !accepts_tasks() || !owner_is_alive(loader.owner) {
            return;
        }
        // One batch, so a view that panics on the failure does so with the next one started.
        batch(|| {
            loader.start_waiting();
            if !self.answered.get() {
                let error = AssetError::transient("the request ended without an answer");
                loader.settle(&self.id, Err(error));
            }
        });
    }
}

const DEFAULT_RETRY_BASE: Duration = Duration::from_secs(1);
const DEFAULT_RETRY_MAX: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
struct Backoff {
    base: Duration,
    max: Duration,
}

impl Backoff {
    fn delay(self, failures: u32) -> Duration {
        let doublings = failures.saturating_sub(1).min(32);
        self.base.saturating_mul(1u32 << doublings).min(self.max)
    }
}

struct Entry<V: Clone + Send + 'static> {
    signal: RwSignal<AssetState<V>>,
    failures: u32,
    /// When it may be asked for again, for one that failed transiently.
    due: Option<Instant>,
    /// What asks for it by itself once it is due, if it is on screen then.
    retry: Option<Timer>,
}

impl<V: Clone + Send + 'static> Inner<V> {
    /// Writes what came of `id` before anything else that may panic, so it never stays loading.
    fn settle(self: &Rc<Self>, id: &str, outcome: Result<V, AssetError>) {
        let mut wait = None;
        let (signal, state) = {
            let mut states = self.states.borrow_mut();
            let Some(entry) = states.get_mut(id) else {
                return;
            };
            let state = match outcome {
                Ok(value) => {
                    entry.failures = 0;
                    AssetState::Ready(value)
                }
                Err(error) => {
                    entry.failures = entry.failures.saturating_add(1);
                    if error.is_transient() {
                        wait = Some(self.backoff.get().delay(entry.failures));
                    }
                    AssetState::Failed(error)
                }
            };
            entry.due = wait.map(|wait| thread_clock_now() + wait);
            entry.retry = None;
            (entry.signal, state)
        };
        batch(|| {
            signal.set(state);
            if let Some(wait) = wait {
                self.retry_after(id, wait);
            }
        });
    }

    fn retry_after(self: &Rc<Self>, id: &str, wait: Duration) {
        let loader = Rc::downgrade(self);
        let shown = id.to_string();
        let timer = with_owner(Some(self.owner), || {
            run_after(wait, move || Self::retry_shown(&loader, shown))
        });
        if let Some(entry) = self.states.borrow_mut().get_mut(id) {
            entry.retry = Some(timer);
        }
    }

    /// Asks again for `id` if something shows it. Nobody else is worth a request, so it stays due until it is next read.
    fn retry_shown(loader: &Weak<Self>, id: String) {
        let Some(loader) = loader.upgrade() else {
            return;
        };
        let shown = loader
            .states
            .borrow()
            .get(&id)
            .is_some_and(|entry| entry.signal.has_subscribers());
        if shown {
            loader.ask_again(id);
        }
    }

    fn ask_again(self: &Rc<Self>, id: String) {
        let signal = {
            let mut states = self.states.borrow_mut();
            let Some(entry) = states.get_mut(&id) else {
                return;
            };
            entry.due = None;
            entry.retry = None;
            entry.signal
        };
        signal.set(AssetState::Loading);
        self.enqueue(id);
    }

    fn enqueue(self: &Rc<Self>, id: String) {
        let asked_in = current_surface();
        self.queue.borrow_mut().push_back(Waiting { id, asked_in });
        self.start_waiting();
    }

    /// Starts those in line for as long as there is a place. One loop for however many requests end as they start, each of which calls this again and leaves the rest to it.
    fn start_waiting(self: &Rc<Self>) {
        struct Started<'a>(&'a Cell<bool>);
        impl Drop for Started<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }

        if self.starting.replace(true) {
            return;
        }
        let _started = Started(&self.starting);
        while let Some(Waiting { id, asked_in }) = self.next_in_line() {
            enter_surface(asked_in, || self.start(id));
        }
    }

    fn next_in_line(&self) -> Option<Waiting> {
        if !accepts_tasks() || self.in_flight.get() >= self.max_in_flight.get() {
            return None;
        }
        self.queue.borrow_mut().pop_front()
    }

    /// Resolves `id` through the cache, then the transport, and writes whichever lands first into its signal.
    ///
    /// One job on `reactive_core`'s task pool per request rather than a worker that loops waiting on the next one: a native target runs it on a pooled thread that retires when idle, a web target queues it as a microtask, and neither is asked to park on a channel the way a perpetual worker's `recv_timeout` would.
    fn start(self: &Rc<Self>, id: String) {
        self.in_flight.set(self.in_flight.get() + 1);
        let key = AssetKey::new(self.decoder.kind(), id.clone());

        let cache = self.cache.clone();
        let transport = Arc::clone(&self.transport);
        let decoder = Arc::clone(&self.decoder);

        let open = Request {
            loader: Rc::clone(self),
            id,
            answered: Cell::new(false),
        };

        // The stream ends once every clone of `out` handed to `transport.load` has dropped — immediately for a cache hit, or whenever the transport's own `reply` eventually runs, sync or not. That is what lets one job stand for the whole request instead of just the part that starts it.
        let request = || {
            spawn_stream(
                move |out: Emitter<Result<V, AssetError>>| {
                    if let Some(bytes) = cache.as_deref().and_then(|c| c.get(&key))
                        && let Ok(value) = decoder.decode(&bytes)
                    {
                        out.emit(Ok(value));
                        return;
                    }
                    let out_reply = out.clone();
                    let decoder_reply = Arc::clone(&decoder);
                    let cache_reply = cache.clone();
                    let reply_key = key.clone();
                    transport.load(
                        &key,
                        Box::new(move |result| {
                            out_reply.emit(decode_and_cache(
                                result,
                                decoder_reply.as_ref(),
                                cache_reply.as_deref(),
                                &reply_key,
                            ));
                        }),
                    );
                },
                move |outcome: Result<V, AssetError>| open.answer(outcome),
                || {},
            )
        };
        with_owner(Some(self.owner), request)
            .named(self.decoder.kind())
            .with_origin(self.made_at);
    }
}

/// The cache write sits behind the same `?` that already proved the bytes decoded, so a failed decode cannot reach [`AssetCache::put`] by construction, not by a caller remembering to check first.
fn decode_and_cache<V: Clone + Send + 'static>(
    result: Result<Vec<u8>, AssetError>,
    decoder: &dyn AssetDecoder<Output = V>,
    cache: Option<&dyn AssetCache>,
    key: &AssetKey,
) -> Result<V, AssetError> {
    let bytes = result?;
    let value = decoder.decode(&bytes)?;
    if let Some(cache) = cache {
        cache.put(key, &bytes);
    }
    Ok(value)
}

/// Resolves ids into `V` through a cache-then-transport pipeline, reactively: [`get`](Self::get) returns at once with a signal that advances `Loading` → `Ready`/`Failed` as the answer arrives.
///
/// A concrete type rather than a trait: nothing here needs to be dyn-safe, so [`get_or`](Self::get_or) takes its fallback as a plain `impl FnOnce` — a shape a trait with this method could not have had at all. What varies is behind it, in the three roles it composes. One loader serves one [`AssetDecoder::Output`] — an application with both SVGs and bitmaps builds two, sharing a transport and a cache between them if it wants to.
///
/// Every read for an id already loading or loaded shares the request that started it, so a screen full of the same icon costs one transport call, not one per widget that asked. An id that failed transiently is requested again once its [backoff](Self::with_retry_backoff) has passed: by itself while something on screen reads it, and otherwise the next time it is read.
///
/// Requests beyond [`with_max_in_flight`](Self::with_max_in_flight) — 1 by default — queue and start as earlier ones finish, so the loader throttles concurrency itself rather than leaving that to the transport. An id waiting for its backoff is not one of them.
///
/// The signals and the requests belong to the loader, not to whoever asked first: an asset is still there once that component, or its whole window, is gone. `!Send` by construction, since those signals live on the UI thread: construct it there and keep it there, in a `thread_local!` or a field of the app, for as long as anything reads from it. Dropping it frees its signals and drops what is still in flight, and reading one of them afterwards panics as reading any freed signal does.
pub struct AssetLoader<V: Clone + Send + 'static> {
    inner: Rc<Inner<V>>,
}

impl<V: Clone + Send + 'static> AssetLoader<V> {
    /// A loader over `transport`, decoding through `decoder` and, when given, keeping resolved bytes in `cache`.
    #[track_caller]
    pub fn new(
        transport: Arc<dyn AssetTransport>,
        cache: Option<Arc<dyn AssetCache>>,
        decoder: Arc<dyn AssetDecoder<Output = V>>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                // In the ambient world, which outlives every window: closing the one it was made in would cancel its retries.
                owner: enter_surface(None, || detached(|| root_scope().id())),
                made_at: Location::caller(),
                transport,
                cache,
                decoder,
                states: RefCell::new(HashMap::new()),
                backoff: Cell::new(Backoff {
                    base: DEFAULT_RETRY_BASE,
                    max: DEFAULT_RETRY_MAX,
                }),
                queue: RefCell::new(VecDeque::new()),
                in_flight: Cell::new(0),
                max_in_flight: Cell::new(DEFAULT_MAX_IN_FLIGHT),
                starting: Cell::new(false),
            }),
        }
    }

    /// How many requests may be open against the transport at once; the rest wait their turn. Clamped to at least 1.
    pub fn with_max_in_flight(self, max: usize) -> Self {
        self.inner.max_in_flight.set(max.max(1));
        self
    }

    /// How long an id that failed transiently waits before it is requested again: `base` after the first failure, doubling with each consecutive one up to `max`. Defaults to 1 s and 60 s.
    pub fn with_retry_backoff(self, base: Duration, max: Duration) -> Self {
        self.inner.backoff.set(Backoff { base, max });
        self
    }

    /// A reactive handle to the asset named `id`. Reading it subscribes the caller and, on first ask, starts resolving it; a later call for the same id returns the same signal instead of asking the transport again — unless the id failed transiently and its backoff has passed, in which case the same signal goes back to `Loading` and the request is repeated.
    pub fn get(&self, id: &str) -> ReadSignal<AssetState<V>> {
        let known = self.inner.states.borrow().get(id).map(|entry| {
            let due = entry.due.is_some_and(|due| due <= thread_clock_now());
            (entry.signal, due)
        });
        if let Some((signal, due)) = known {
            if due {
                self.inner.ask_again(id.to_string());
            }
            return signal.read_only();
        }
        let handle = with_owner(Some(self.inner.owner), || signal(AssetState::Loading));
        self.inner.states.borrow_mut().insert(
            id.to_string(),
            Entry {
                signal: handle,
                failures: 0,
                due: None,
                retry: None,
            },
        );
        self.inner.enqueue(id.to_string());
        handle.read_only()
    }

    /// The resolved asset, or `fallback()` while it is still loading or has failed. Reads reactively, so a widget calling this re-renders once the asset lands.
    pub fn get_or(&self, id: &str, fallback: impl FnOnce() -> V) -> V {
        match self.get(id).get() {
            AssetState::Ready(value) => value,
            _ => fallback(),
        }
    }
}

impl<V: Clone + Send + 'static> Drop for AssetLoader<V> {
    fn drop(&mut self) {
        dispose_owner(self.inner.owner);
    }
}

#[cfg(test)]
#[path = "async_asset.test.rs"]
mod tests;

#[cfg(test)]
#[path = "async_asset.loader.test.rs"]
mod loader_tests;
