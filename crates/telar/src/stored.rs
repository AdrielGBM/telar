//! [`Stored`]: a signal whose value is kept from one run of the application to the next.

use std::any::{Any, type_name};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use reactive_core::{AtDisposal, Pace, Paced, RwSignal, batch, effect, untrack};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::hot_state;

/// How long a value rests before it is written, since a store may write everything it holds each time.
const WRITE_DELAY: Duration = Duration::from_millis(500);

/// The start of every key Telar keeps something of its own under.
const RESERVED: &[u8] = b"telar.";

/// The start of the key a kept signal is carried across a hot reload and into a page under.
pub(crate) const CARRIED_UNDER: &str = "@telar/stored/";

/// Something a person chose, kept between runs: the key it is kept under, its type and the version of what is written. Declare it once, as a constant, and ask for its [signal](Self::signal) wherever it is read or changed:
///
/// ```no_run
/// use telar::Stored;
///
/// pub const FONT_SIZE: Stored<f32> = Stored::new("reader.font_size", 1);
///
/// let size = FONT_SIZE.signal(16.0);
/// size.set(18.0); // the next run starts at 18
/// ```
///
/// It is kept in the [`PreferenceStore`](crate::PreferenceStore) of the target, as JSON beside its version.
pub struct Stored<T: 'static> {
    key: &'static str,
    version: u32,
    migrate: Option<Migrate<T>>,
}

type Migrate<T> = fn(Option<u32>, &str) -> Option<T>;

impl<T> Clone for Stored<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Stored<T> {}

impl<T> Stored<T> {
    /// What is kept under `key`, written as `version`. Raise the version when what the type is written as changes, or when what it says no longer means the same.
    ///
    /// Telar keeps its own choices under keys that start with `telar.`, so one of those does not compile:
    ///
    /// ```compile_fail,E0080
    /// const SCHEME: telar::Stored<String> = telar::Stored::new("telar.scheme", 1);
    /// ```
    ///
    /// # Panics
    ///
    /// Where it is not a constant, for a key that starts with `telar.`.
    pub const fn new(key: &'static str, version: u32) -> Self {
        assert!(
            !is_reserved(key),
            "keys that start with `telar.` are Telar's own"
        );
        Self {
            key,
            version,
            migrate: None,
        }
    }

    /// Reads what an earlier version of the application kept: `read` is handed the version it was written as and its JSON, or `None` and the text as it is where something else than a `Stored` wrote it. What it answers is kept as this version from then on; for a `None` the signal starts at its default.
    ///
    /// ```
    /// use telar::Stored;
    ///
    /// /// Kept in points until version 2, and in pixels since.
    /// pub const FONT_SIZE: Stored<f32> =
    ///     Stored::new("reader.font_size", 2).migrate(|version, text| match version {
    ///         Some(1) => text.parse::<f32>().ok().map(|points| points * 4.0 / 3.0),
    ///         _ => None,
    ///     });
    /// ```
    pub const fn migrate(self, read: fn(Option<u32>, &str) -> Option<T>) -> Self {
        Self {
            migrate: Some(read),
            ..self
        }
    }
}

const fn is_reserved(key: &str) -> bool {
    let key = key.as_bytes();
    let mut at = 0;
    while at < RESERVED.len() {
        if at == key.len() || key[at] != RESERVED[at] {
            return false;
        }
        at += 1;
    }
    true
}

impl<T: Clone + Serialize + DeserializeOwned + 'static> Stored<T> {
    /// The signal that holds the value: the same one wherever this is asked for, holding what the last run left or, where nothing is kept, the `default` it was first asked for with. It belongs to no component.
    ///
    /// A change is written once it has rested for half a second, so a slider being dragged is written once, and at once as the application may not run again (see [`on_leaving`](crate::on_leaving)). A default is not written, so a later version of the application may choose another.
    ///
    /// What is kept and cannot be read, in another version that nothing [migrates](Self::migrate) among it, is reported and left where it is until the value changes.
    ///
    /// # Panics
    ///
    /// If the same key is asked for as another type or another version.
    pub fn signal(&self, default: T) -> RwSignal<T> {
        let known = KEPT.with(|kept| kept.borrow().get(self.key).cloned());
        let Some(known) = known else {
            let made = untrack(|| Keeping::start(*self, default));
            let signal = made.signal;
            KEPT.with(|kept| kept.borrow_mut().insert(self.key, made));
            return signal;
        };
        match (Rc::clone(&known) as Rc<dyn Any>).downcast::<Keeping<T>>() {
            Ok(known) if known.stored.version == self.version => known.signal,
            _ => panic!(
                "`{}` is kept as {}, and asked for as {}",
                self.key,
                known.described(),
                self.described(),
            ),
        }
    }

    fn described(&self) -> String {
        format!("version {} of {}", self.version, type_name::<T>())
    }

    fn written(&self, value: &T) -> Option<String> {
        let written = Written {
            version: self.version,
            value,
        };
        hot_state::encode(self.key, &written)
    }

    /// What the store holds, in `Kept::value`, with the text that stands for it unless it is to be written again.
    fn read(&self) -> Option<Kept<T>> {
        let text = services_core::stored_preference(self.key)?;
        let (version, text) = match serde_json::from_str::<Written<serde_json::Value>>(&text) {
            Ok(written) if written.version == self.version => {
                let json = written.value.to_string();
                match serde_json::from_value(written.value) {
                    Ok(value) => {
                        return Some(Kept {
                            text: self.written(&value),
                            value,
                        });
                    }
                    Err(_) => (Some(written.version), json),
                }
            }
            Ok(written) => (Some(written.version), written.value.to_string()),
            Err(_) => (None, text),
        };
        let migrated = self.migrate.and_then(|migrate| migrate(version, &text));
        if migrated.is_none() {
            let written_as = match version {
                Some(version) => format!("version {version}"),
                None => "no version".to_owned(),
            };
            tracing::warn!(
                "what is kept under `{}` is of {written_as} and does not read as {}, so it starts from its default",
                self.key,
                self.described(),
            );
        }
        migrated.map(|value| Kept { value, text: None })
    }
}

/// What is written under a key.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written<V> {
    version: u32,
    value: V,
}

struct Kept<T> {
    value: T,
    text: Option<String>,
}

/// A signal and what writes it.
struct Keeping<T: 'static> {
    stored: Stored<T>,
    signal: RwSignal<T>,
    /// The text that stands for what the store holds, or for the default where it holds nothing. `None` for what it holds in another form.
    said: Rc<RefCell<Option<String>>>,
    write: Paced<String>,
}

trait Keep: Any {
    fn described(&self) -> String;

    /// Takes what the store holds in place of what the signal does, if it holds something.
    fn take_kept(&self);

    /// Takes the value a hot reload or a page carried, as the JSON `carried`.
    #[cfg(any(
        feature = "dev",
        feature = "prerender",
        all(feature = "web-dom", target_arch = "wasm32")
    ))]
    fn take_carried(&self, carried: String);

    /// Writes now what waits to rest.
    #[cfg(feature = "testing")]
    fn write_now(&self);
}

reactive_core::dropless_thread_local! {
    static KEPT: released HashMap<&'static str, Rc<dyn Keep>> = HashMap::new();
    static HELD_BACK: Cell<bool> = const { Cell::new(false) };
}

impl<T: Clone + Serialize + DeserializeOwned + 'static> Keeping<T> {
    fn start(stored: Stored<T>, default: T) -> Rc<Self> {
        let kept = match HELD_BACK.get() {
            true => None,
            false => stored.read(),
        };
        let (value, text) = match kept {
            Some(kept) => (kept.value, kept.text),
            None => {
                let text = stored.written(&default);
                (default, text)
            }
        };
        let said = Rc::new(RefCell::new(text));
        let _lasting = reactive_core::detached(reactive_core::owner_scope);
        let write = Pace::debounce(WRITE_DELAY).run(AtDisposal::Run, move |text: String| {
            services_core::store_preference(stored.key, Some(&text));
        });
        let signal = hot_state::hot_signal(&format!("{CARRIED_UNDER}{}", stored.key), value);
        let keeping = Rc::new(Self {
            stored,
            signal,
            said: Rc::clone(&said),
            write,
        });
        if HELD_BACK.get() {
            keeping.count_as_kept();
        }
        effect(move || {
            let text = signal.with(|value| stored.written(value));
            if let Some(text) = text
                && said.borrow().as_ref() != Some(&text)
            {
                said.replace(Some(text.clone()));
                write.call(text);
            }
        });
        keeping
    }

    /// Takes the value the signal holds as what the store does, so it is not written.
    fn count_as_kept(&self) {
        let text = self.signal.peek_with(|value| self.stored.written(value));
        self.said.replace(text);
    }
}

impl<T: Clone + Serialize + DeserializeOwned + 'static> Keep for Keeping<T> {
    fn described(&self) -> String {
        self.stored.described()
    }

    fn take_kept(&self) {
        if let Some(kept) = self.stored.read() {
            self.write.cancel();
            self.said.replace(kept.text);
            self.signal.set(kept.value);
        }
    }

    #[cfg(any(
        feature = "dev",
        feature = "prerender",
        all(feature = "web-dom", target_arch = "wasm32")
    ))]
    fn take_carried(&self, carried: String) {
        let Some(value) = hot_state::decode(self.stored.key, carried) else {
            return;
        };
        if HELD_BACK.get() {
            self.said.replace(self.stored.written(&value));
        }
        self.signal.set(value);
    }

    #[cfg(feature = "testing")]
    fn write_now(&self) {
        self.write.flush();
    }
}

/// Starts another run of the application on the thread: it finds what the last one left in the store, in signals of its own.
#[cfg(feature = "testing")]
pub(crate) fn start_run() {
    let last = KEPT.with(|kept| kept.take());
    for keeping in last.values() {
        keeping.write_now();
    }
}

/// Starts a run on the thread that finds nothing kept, whatever ran before it.
#[cfg(feature = "previews")]
pub(crate) fn start_afresh() {
    start_run();
    services_core::forget_run_memory();
    remote_core::engine::forget_left();
}

/// Leaves what is kept where it is until [`take_kept`], so the tree that takes a prerendered page over is built from what the page was.
pub(crate) fn hold_back() {
    HELD_BACK.set(true);
}

/// Takes what the store in force holds for every signal asked for so far, and has the next ones start from it.
pub(crate) fn take_kept() {
    HELD_BACK.set(false);
    let kept: Vec<_> = KEPT.with(|kept| kept.borrow().values().cloned().collect());
    batch(|| {
        for keeping in kept {
            keeping.take_kept();
        }
    });
}

/// Takes the value carried for the signal under `key`, if it was asked for already, and hands it back otherwise.
#[cfg(any(
    feature = "dev",
    feature = "prerender",
    all(feature = "web-dom", target_arch = "wasm32")
))]
pub(crate) fn take_carried(key: &str, carried: String) -> Option<String> {
    let known = KEPT.with(|kept| kept.borrow().get(key).cloned());
    match known {
        Some(keeping) => {
            keeping.take_carried(carried);
            None
        }
        None => Some(carried),
    }
}

#[cfg(test)]
#[path = "stored.test.rs"]
mod tests;
