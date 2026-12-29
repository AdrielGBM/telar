//! Assets that resolve later: the three roles that resolve one, and what assembles them into the state a view reads.
//!
//! [`AssetTransport`] gets the bytes, a [`ByteStore`] keeps them and an [`AssetDecoder`] makes something of them; [`AssetLoader`] is the three together, over the same entries remote data is held in. This crate ships none of them: `telar-dynamic` carries transports and decoders of ours, and an application's own come in through the same door.

mod line;

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::future::pending;
use std::panic::{AssertUnwindSafe, Location, catch_unwind};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use lifecycle_core::use_connection;
use reactive_core::{effect, run_on_worker, spawn_future};
use remote_core::engine::{Family, Home, Rules, Tries};
use remote_core::{ByteStore, Failure, LocalFuture, RemoteState, Retry, StoreKey};

use line::Line;

/// What names one asset: the id an application or a `.rsx` file writes (`"mdi/home"`, `"en-US"`), and what kind of thing it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetKey {
    /// Tells two things of one id apart, an SVG and a bitmap both called `logo`. It is the decoder's to say: see [`AssetDecoder::kind`].
    pub kind: &'static str,
    /// Which one of its kind, such as a path.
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

    fn in_store(&self) -> StoreKey {
        StoreKey::new(self.kind, self.id.clone())
    }
}

/// Why an asset could not be had: its bytes did not arrive, or nothing could be made of them. It carries a message for the log and whether asking again could go better.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetError {
    message: String,
    retry: Retry,
}

impl AssetError {
    /// A failure that answers the same way every time, such as a missing resource or bytes that do not decode, so it is never asked for again by itself.
    pub fn permanent(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry: Retry::Never,
        }
    }

    /// A failure that may clear by itself, such as a busy server, so it is asked for again.
    pub fn transient(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry: Retry::Backoff,
        }
    }

    /// A failure whose source said when to come back, as a `Retry-After` does.
    pub fn transient_for(message: impl Into<String>, time: Duration) -> Self {
        Self {
            message: message.into(),
            retry: Retry::After(time),
        }
    }

    /// Whether the failure may clear by itself.
    pub fn is_transient(&self) -> bool {
        self.retry != Retry::Never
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

impl Failure for AssetError {
    fn retry(&self) -> Retry {
        self.retry
    }
}

/// Gets the bytes behind an [`AssetKey`], from a network, a directory or a bundle, with no opinion on what they are of, so one transport serves every loader that reads through it.
///
/// ```
/// use remote_core::LocalFuture;
/// use telar_ui_core::{AssetError, AssetKey, AssetTransport};
///
/// struct Bundled;
///
/// impl AssetTransport for Bundled {
///     fn load(&self, key: AssetKey) -> LocalFuture<Result<Vec<u8>, AssetError>> {
///         Box::pin(async move {
///             match &*key.id {
///                 "logo" => Ok(b"<svg/>".to_vec()),
///                 _ => Err(AssetError::permanent("it is not in the bundle")),
///             }
///         })
///     }
///
///     fn needs_network(&self) -> bool {
///         false
///     }
/// }
/// ```
pub trait AssetTransport: 'static {
    /// Asks for `key`. The future is polled on the UI thread, so nothing in it has to be `Send` and it must not block: work that does goes in `run_on_worker`. It is dropped where it stands once nobody waits for the asset, which is what gives up on a request.
    fn load(&self, key: AssetKey) -> LocalFuture<Result<Vec<u8>, AssetError>>;

    /// Whether it is no use asking while there is no network. What is asked for then waits until there is one.
    fn needs_network(&self) -> bool;
}

/// Turns bytes into what a widget holds, an `Arc<SvgData>` or a `&'static Catalog`, for one type of resource. It is `Send` because it runs on a worker.
pub trait AssetDecoder: Send + Sync + 'static {
    /// Names this type of resource, which keeps its assets apart from others of the same id: [`AssetKey::kind`]. Always the same for one decoder.
    fn kind(&self) -> &'static str;

    /// What the bytes become: `Clone` because every reader is handed one, `Send` because it is made on a worker.
    type Output: Clone + Send + 'static;

    /// Makes something of `bytes`, or says why they are no such asset.
    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError>;
}

const RETRY_REST: Duration = Duration::from_secs(1);
const LONGEST_RETRY_REST: Duration = Duration::from_secs(60);

// A browser has no workers, so each one decoded is time taken from the frame it is decoded in.
const DECODED_AT_ONCE: usize = if cfg!(target_arch = "wasm32") { 1 } else { 4 };

/// What was decoded. Each arrival is another one, however alike: comparing two would walk every path or every pixel of both.
struct Decoded<V>(V);

impl<V> PartialEq for Decoded<V> {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

struct Roles<V: Clone + Send + 'static> {
    transport: Rc<dyn AssetTransport>,
    store: Option<Rc<dyn ByteStore>>,
    decoder: Arc<dyn AssetDecoder<Output = V>>,
    /// Where the loader was made, which is what its requests say started them.
    made_at: &'static Location<'static>,
    /// The ids whose bytes in the store are no longer true, with how many of their removals have yet to end.
    outdated: RefCell<HashMap<String, usize>>,
}

/// The assets of one cache of remote data: that of the thread, which every window shares, or that of a surface shown apart from the rest, as every preview is.
struct Shelf<V: Clone + Send + 'static> {
    /// The cache it stands beside.
    beside: Home,
    /// What its entries and its requests go with.
    home: Home,
    roles: Rc<Roles<V>>,
    family: Family<AssetKey, Decoded<V>, AssetError>,
    /// Those asking the transport.
    asking: Rc<Line>,
    /// Those reading the store or decoding.
    decoding: Rc<Line>,
}

/// Resolves ids into what a decoder makes of their bytes: [`get`](Self::get) answers at once where an asset stands, and whoever reads it reads it again as that changes.
///
/// One loader serves one type of resource. An application with SVGs and bitmaps makes two, which may share a transport and a store.
///
/// - **An id is asked for once**, however many read it, and only [so many](Self::with_max_in_flight) are at the transport at a time. One nobody follows any more leaves the line before its turn.
/// - **What may answer later is asked for again** by itself while something follows it, after a [rest](Self::with_retry_backoff) that doubles each time, for as long as it takes unless there is a [limit](Self::with_retries). A failure that would answer the same is final until it is [invalidated](Self::invalidate).
/// - **With no network** nothing is asked of a transport that needs one, and what the store holds is shown all the same.
/// - **What nothing has read for a while is let go**, from five minutes on, and read again from the store.
///
/// Every window shares what a loader holds, and an asset does not go with the component that asked for it first. Keep the loader on the UI thread, in a thread-local or a field of the application; dropping it gives up on what it was still asking for.
pub struct AssetLoader<V: Clone + Send + 'static> {
    roles: Rc<Roles<V>>,
    rules: Rules,
    max_in_flight: usize,
    shelves: RefCell<Vec<Rc<Shelf<V>>>>,
}

impl<V: Clone + Send + 'static> AssetLoader<V> {
    /// A loader over `transport`, decoding through `decoder` and, when given, keeping the bytes that decoded in `store`.
    #[track_caller]
    pub fn new(
        transport: Rc<dyn AssetTransport>,
        store: Option<Rc<dyn ByteStore>>,
        decoder: Arc<dyn AssetDecoder<Output = V>>,
    ) -> Self {
        Self {
            roles: Rc::new(Roles {
                transport,
                store,
                decoder,
                made_at: Location::caller(),
                outdated: RefCell::default(),
            }),
            rules: Rules {
                fresh_for: None,
                tries: Tries {
                    limit: None,
                    rest: RETRY_REST,
                    longest_rest: LONGEST_RETRY_REST,
                },
                // The store is read with no network too: what waits for one is the line before the transport.
                needs_network: false,
                accepts_refusals: true,
                ..Rules::default()
            },
            max_in_flight: 1,
            shelves: RefCell::default(),
        }
    }

    /// How many requests may be open against the transport at once, 1 unless told otherwise; the rest wait their turn. An id waiting to be asked for again is not one of them.
    pub fn with_max_in_flight(mut self, max: usize) -> Self {
        self.max_in_flight = max;
        self
    }

    /// How long an id that failed rests before it is asked for again: `base` after the first failure, and twice as long after each one that follows, up to `max`. 1 s and 60 s unless told otherwise.
    pub fn with_retry_backoff(mut self, base: Duration, max: Duration) -> Self {
        self.rules.tries.rest = base;
        self.rules.tries.longest_rest = max;
        self
    }

    /// How many times in a row an id is asked for again before it is taken to have failed. It is then asked for again as somebody comes back to the application, as the network returns and once it is [invalidated](Self::invalidate).
    pub fn with_retries(mut self, times: u32) -> Self {
        self.rules.tries.limit = Some(times);
        self
    }

    /// Where the asset `id` stands, asked for if nobody did. Read in a view, an effect or a memo it is followed: whoever reads it reads it again as it arrives. It is never [`RemoteState::Idle`], since reading it asks for it, and it stays [`RemoteState::Loading`] while it is asked for again.
    pub fn get(&self, id: &str) -> RemoteState<V, AssetError> {
        let shelf = self.shelf();
        let state = shelf.family.read(self.key(id), self.roles.made_at);
        match state {
            RemoteState::Idle => RemoteState::Idle,
            RemoteState::Loading => RemoteState::Loading,
            RemoteState::Ready(decoded) => RemoteState::Ready(decoded.0.clone()),
            RemoteState::Failed(error) => RemoteState::Failed(error),
        }
    }

    /// The asset, or `fallback()` while it has not arrived or could not be had, followed as [`get`](Self::get) follows it.
    pub fn get_or(&self, id: &str, fallback: impl FnOnce() -> V) -> V {
        self.get(id).into_ready().unwrap_or_else(fallback)
    }

    /// Says that `id` is no longer what it was. What is kept of it is let go of, and it is asked for again at once if something follows it, else the next time it is read. What was there is shown meanwhile.
    pub fn invalidate(&self, id: &str) {
        *self
            .roles
            .outdated
            .borrow_mut()
            .entry(id.to_owned())
            .or_default() += 1;
        let key = self.key(id);
        self.shelf().remove_from_store(&key);
        let shelves = self.shelves.borrow().clone();
        for shelf in shelves {
            shelf.family.invalidate(&key);
        }
    }

    fn key(&self, id: &str) -> AssetKey {
        AssetKey::new(self.roles.decoder.kind(), id)
    }

    /// The assets that stand beside the cache in force.
    fn shelf(&self) -> Rc<Shelf<V>> {
        let beside = Home::in_force();
        let known = self
            .shelves
            .borrow()
            .iter()
            .find(|shelf| shelf.beside == beside)
            .cloned();
        if let Some(shelf) = known {
            return shelf;
        }
        let shelf = Shelf::new(
            beside,
            Rc::clone(&self.roles),
            self.rules,
            self.max_in_flight,
        );
        let gone = {
            let mut shelves = self.shelves.borrow_mut();
            let gone: Vec<_> = shelves
                .extract_if(.., |shelf| !shelf.home.is_alive())
                .collect();
            shelves.push(Rc::clone(&shelf));
            gone
        };
        drop(gone);
        shelf
    }
}

impl<V: Clone + Send + 'static> Drop for AssetLoader<V> {
    fn drop(&mut self) {
        for shelf in self.shelves.take() {
            shelf.home.end();
        }
    }
}

impl<V: Clone + Send + 'static> Shelf<V> {
    fn new(beside: Home, roles: Rc<Roles<V>>, rules: Rules, max_in_flight: usize) -> Rc<Self> {
        let home = beside.nested();
        let asking = Line::new(max_in_flight);
        if roles.transport.needs_network() {
            let asking = Rc::clone(&asking);
            home.enter(|| {
                effect(move || asking.set_open(use_connection().may_answer()));
            });
        }
        Rc::new_cyclic(|shelf: &Weak<Self>| {
            let shelf = Weak::clone(shelf);
            let source = move |key| {
                let shelf = shelf.upgrade();
                async move {
                    match shelf {
                        Some(shelf) => shelf.resolve(key).await,
                        // The loader is gone, and this with it before it is polled again.
                        None => pending().await,
                    }
                }
            };
            Self {
                beside,
                home,
                family: Family::new(home, roles.decoder.kind(), rules, source),
                roles,
                asking,
                decoding: Line::new(DECODED_AT_ONCE),
            }
        })
    }

    async fn resolve(&self, key: AssetKey) -> Result<Decoded<V>, AssetError> {
        if let Some(kept) = self.kept(&key).await {
            return Ok(Decoded(kept));
        }
        let place = self.asking.enter().await;
        if !self.family.keeps_asking(&key) {
            return pending().await;
        }
        let bytes = self.roles.transport.load(key.clone()).await?;
        drop(place);
        let place = self.decoding.enter().await;
        let (value, bytes) = self.decoded(bytes).await;
        drop(place);
        let value = value?;
        self.keep(&key, bytes);
        Ok(Decoded(value))
    }

    /// What the store holds of `key`, if something can still be made of it.
    async fn kept(&self, key: &AssetKey) -> Option<V> {
        let store = self.roles.store.as_ref()?;
        if self.roles.outdated.borrow().contains_key(&key.id) {
            return None;
        }
        let _place = self.decoding.enter().await;
        let bytes = store.read(&key.in_store()).await?;
        self.decoded(bytes).await.0.ok()
    }

    async fn decoded(&self, bytes: Vec<u8>) -> (Result<V, AssetError>, Vec<u8>) {
        let decoder = Arc::clone(&self.roles.decoder);
        run_on_worker(move |_| {
            let decoding = AssertUnwindSafe(|| decoder.decode(&bytes));
            let value = catch_unwind(decoding).unwrap_or_else(|_| {
                let message = format!("decoding the {} panicked", decoder.kind());
                Err(AssetError::permanent(message))
            });
            (value, bytes)
        })
        .await
    }

    /// Hands `bytes` to the store apart from the request, which has its answer. They decoded, so what a server says in place of an asset is never kept.
    fn keep(&self, key: &AssetKey, bytes: Vec<u8>) {
        if let Some(store) = &self.roles.store {
            self.in_background(store.write(&key.in_store(), bytes), || {});
        }
    }

    fn remove_from_store(&self, key: &AssetKey) {
        let (roles, id) = (Rc::clone(&self.roles), key.id.clone());
        let removed = move || {
            let mut outdated = roles.outdated.borrow_mut();
            if let Entry::Occupied(mut left) = outdated.entry(id) {
                match left.get() {
                    1 => drop(left.remove()),
                    _ => *left.get_mut() -= 1,
                }
            }
        };
        match &self.roles.store {
            Some(store) => self.in_background(store.remove(&key.in_store()), removed),
            None => removed(),
        }
    }

    fn in_background(&self, work: LocalFuture<()>, then: impl FnOnce() + 'static) {
        let task = self.home.enter(|| spawn_future(work, move |()| then()));
        task.named(self.roles.decoder.kind())
            .with_origin(self.roles.made_at);
    }
}

#[cfg(test)]
#[path = "async_asset.loader.test.rs"]
mod loader_tests;

#[cfg(test)]
#[path = "async_asset.test.rs"]
mod tests;
