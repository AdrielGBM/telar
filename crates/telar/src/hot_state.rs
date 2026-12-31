//! Hot-reload state preservation: a dylib-local registry of serializable signals. The host asks the outgoing dylib for a JSON snapshot (through its `snapshot` entry), hands it to the incoming dylib (through its `restore` entry), and `hot_signal` consumes the restored values as components remount. A prerendered page carries the same snapshot, and the browser that takes it over restores it the same way.

#[cfg(any(
    feature = "dev",
    feature = "prerender",
    all(feature = "web-dom", target_arch = "wasm32")
))]
mod carried;
#[cfg(feature = "prerender")]
pub(crate) use carried::snapshot;
#[cfg(any(
    feature = "dev",
    feature = "prerender",
    all(feature = "web-dom", target_arch = "wasm32")
))]
pub(crate) use carried::{REMOTE_KEY, restore};
#[cfg(any(feature = "dev", feature = "prerender"))]
pub use carried::{hot_restore_json, hot_snapshot_json};

use std::collections::{HashMap, HashSet};

use reactive_core::RwSignal;
use serde::Deserialize;
use serde::Serialize;

#[cfg(any(feature = "dev", feature = "prerender"))]
type HotReader = Box<dyn Fn() -> Option<String>>;

#[cfg(any(feature = "dev", feature = "prerender"))]
#[derive(Default)]
struct Registry {
    next_instance: u64,
    live: HashMap<String, (u64, HotReader)>,
    kept: HashMap<String, (u64, String)>,
}

// The maps leak per reload, which is fine on a dev-only path.
reactive_core::dropless_thread_local! {
    #[cfg(any(feature = "dev", feature = "prerender"))]
    static REGISTRY: released Registry = Registry::default();
    // Carried over from the previous dylib or the prerendered page being taken over, consumed by `hot_signal` on mount.
    static PENDING: released HashMap<String, String> = HashMap::new();
    static WARNED: released HashSet<(Side, String)> = HashSet::new();
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Serialize,
    Deserialize,
}

fn warn_once(side: Side, key: &str, error: &serde_json::Error) {
    let first = WARNED.with(|w| w.borrow_mut().insert((side, key.to_string())));
    if !first {
        return;
    }
    match side {
        Side::Serialize => {
            tracing::warn!("the signal `{key}` cannot be serialized, so it is not kept: {error}")
        }
        Side::Deserialize => tracing::warn!(
            "the signal `{key}` cannot be restored, so it starts from its initial value: {error}"
        ),
    }
}

/// `value` as JSON, or `None` with the first failure of `key` reported.
pub(crate) fn encode<T: Serialize>(key: &str, value: &T) -> Option<String> {
    serde_json::to_string(value)
        .inspect_err(|error| warn_once(Side::Serialize, key, error))
        .ok()
}

/// What the JSON `raw` stands for, or `None` with the first failure of `key` reported.
pub(crate) fn decode<T: Deserialize<'static>>(key: &str, raw: String) -> Option<T> {
    // Leaked so a value may borrow from it (`&'static str`): one restore's bytes, on a path that already leaks per reload.
    let raw: &'static str = Box::leak(raw.into_boxed_str());
    serde_json::from_str(raw)
        .inspect_err(|error| warn_once(Side::Deserialize, key, error))
        .ok()
}

/// As [`reactive_core::signal`], but keyed: the value is captured in the hot-reload snapshot and restored across dylib swaps in `cargo telar dev`. If two instances share a key, the last one mounted wins the snapshot and both restore to the same value. The signal belongs to the component that made it and is freed with it; its last value is kept for the snapshot when that owner is disposed.
///
/// A build with no reload to survive and no prerendered page to take over leaves the key unread, so state written by hand (a navigation stack, the open tab of a panel) is declared once.
pub fn hot_signal<T>(key: &str, init: T) -> RwSignal<T>
where
    T: Clone + Serialize + Deserialize<'static> + 'static,
{
    let restored = PENDING
        .with(|p| p.borrow_mut().remove(key))
        .and_then(|raw| decode(key, raw));
    let sig = reactive_core::signal(restored.unwrap_or(init));
    // A page being taken over only reads values back; snapshotting is for the two builds that write them.
    #[cfg(any(feature = "dev", feature = "prerender"))]
    register(key, sig);
    sig
}

#[cfg(any(feature = "dev", feature = "prerender"))]
fn register<T: Serialize + Clone + 'static>(key: &str, sig: RwSignal<T>) {
    let reader_key = key.to_string();
    let instance = REGISTRY.with(|r| {
        let mut registry = r.borrow_mut();
        registry.next_instance += 1;
        let instance = registry.next_instance;
        registry.live.insert(
            key.to_string(),
            (
                instance,
                Box::new(move || sig.try_get().and_then(|v| encode(&reader_key, &v))),
            ),
        );
        instance
    });
    let key = key.to_string();
    reactive_core::on_cleanup(move || {
        let Some(value) = sig.try_get().and_then(|v| encode(&key, &v)) else {
            return;
        };
        REGISTRY.with(|r| {
            let mut registry = r.borrow_mut();
            if registry
                .live
                .get(&key)
                .is_some_and(|(id, _)| *id == instance)
            {
                registry.live.remove(&key);
            }
            if registry.kept.get(&key).is_none_or(|(id, _)| *id < instance) {
                registry.kept.insert(key, (instance, value));
            }
        });
    });
}

#[cfg(test)]
#[path = "hot_state.test.rs"]
mod tests;
