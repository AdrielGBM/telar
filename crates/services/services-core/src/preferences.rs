//! What a person chose, kept between runs: a color scheme, a language, whatever the application declares.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};

/// Where preferences are kept, as text under keys the application and Telar name.
///
/// Each runner installs its target's: a file in the app's config directory on the desktop, a terminal and Android, the browser's `localStorage` on the web. A store that cannot keep something — a private window, storage turned off — keeps it for the run and says nothing: a preference that does not survive is a lesser app, not a broken one.
pub trait PreferenceStore: Send + Sync + 'static {
    /// The text kept under `key`, or `None` when nothing is.
    fn get(&self, key: &str) -> Option<String>;

    /// Keeps `value` under `key`, or forgets the key for `None`.
    fn set(&self, key: &str, value: Option<&str>);
}

reactive_local::released_slot! {
    static STORE: Arc<dyn PreferenceStore>;
}

reactive_local::dropless_thread_local! {
    static RUN_MEMORY: released HashMap<TypeId, Arc<dyn Any + Send + Sync>> = HashMap::new();
}

/// Installs the store preferences are kept in. Each runner installs its target's; a later call replaces it.
pub fn set_preference_store(store: Arc<dyn PreferenceStore>) {
    STORE.replace(store);
}

/// The `T` that stands in for this run for what a system keeps between runs, made the first time it is asked for: where a plugin keeps what it has in a test or a preview, which [`system_id`](crate::app_paths::system_id) tells.
///
/// It is the thread's own, so two tests that run at once share nothing, and a visitor that opens the application again finds what the last run left. Each preview that is checked starts with a new one.
pub fn run_memory<T: Default + Send + Sync + 'static>() -> Arc<T> {
    let kind = TypeId::of::<T>();
    let known = RUN_MEMORY.with(|memory| memory.borrow().get(&kind).cloned());
    let memory = known.unwrap_or_else(|| {
        let made: Arc<dyn Any + Send + Sync> = Arc::new(T::default());
        RUN_MEMORY.with(|memory| memory.borrow_mut().insert(kind, Arc::clone(&made)));
        made
    });
    memory
        .downcast()
        .unwrap_or_else(|_| unreachable!("it is kept under its own type"))
}

/// Lets go of every [`run_memory`] of the thread, so what runs next on it finds nothing.
pub fn forget_run_memory() {
    let forgotten = RUN_MEMORY.with(|memory| std::mem::take(&mut *memory.borrow_mut()));
    drop(forgotten);
}

/// The installed store, or one in memory where none was installed — headless, a test, a preview — so a preference still holds for the run. That one is the thread's own, so two tests that run at once do not read what the other keeps.
pub fn preference_store() -> Arc<dyn PreferenceStore> {
    STORE.get().unwrap_or_else(|| run_memory::<MemoryStore>())
}

/// The preference kept under `key`, if any.
pub fn stored_preference(key: &str) -> Option<String> {
    preference_store().get(key)
}

/// Keeps `value` under `key` for the next run, or forgets it for `None`.
pub fn store_preference(key: &str, value: Option<&str>) {
    preference_store().set(key, value);
}

/// Preferences kept for the run and no longer.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl PreferenceStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, value: Option<&str>) {
        let mut values = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match value {
            Some(value) => values.insert(key.to_owned(), value.to_owned()),
            None => values.remove(key),
        };
    }
}

/// The text of the file at `path`, or `None` where there is no such file. Any other failure, an unreadable or non-text file, is an `Err`: a caller that saves over the file afterwards must not, since what it could not read it cannot have kept.
pub fn read_if_present(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Preferences kept in one file, a line per key: the key, a tab, the value, with tabs, newlines and backslashes escaped.
///
/// Read once when opened and written whole on every change that changes something, through [`fs_atomic::write_atomically`]. A file that exists but cannot be read is left alone: the store keeps what is set for the run and never writes, so the file is not replaced by what little this run knows.
pub struct FileStore {
    path: PathBuf,
    values: Mutex<BTreeMap<String, String>>,
    unread: Option<Unread>,
}

/// Why a file was not read, said once as a preference is not saved: the store is opened before an application had the chance to install what logs.
struct Unread {
    error: std::io::Error,
    said: Once,
}

impl FileStore {
    /// The store kept at `path`, with what it already holds. A file that does not exist is an empty store; one that cannot be read or is not text is left as it is, what is set held for the run only, and the first preference that is not saved for it says so in the log.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (values, unread) = match read_if_present(&path) {
            Ok(text) => (text.map_or_else(BTreeMap::new, |text| parse(&text)), None),
            Err(error) => {
                let said = Once::new();
                (BTreeMap::new(), Some(Unread { error, said }))
            }
        };
        Self {
            path,
            values: Mutex::new(values),
            unread,
        }
    }

    fn write(&self, values: &BTreeMap<String, String>) -> std::io::Result<()> {
        fs_atomic::write_atomically(&self.path, render(values).as_bytes())
    }
}

impl PreferenceStore for FileStore {
    fn get(&self, key: &str) -> Option<String> {
        self.values
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, value: Option<&str>) {
        let mut values = self.values.lock().unwrap_or_else(|e| e.into_inner());
        let changed = match value {
            Some(value) => {
                values.insert(key.to_owned(), value.to_owned()).as_deref() != Some(value)
            }
            None => values.remove(key).is_some(),
        };
        if !changed {
            return;
        }
        let path = self.path.display();
        match &self.unread {
            Some(Unread { error, said }) => said.call_once(|| {
                tracing::error!(%path, %error, "preferences could not be read; they will not be saved over the file");
            }),
            None => {
                if let Err(error) = self.write(&values) {
                    tracing::warn!(%path, %error, "preferences were not saved");
                }
            }
        }
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            (c, false) => out.push(c),
        }
    }
    out
}

fn render(values: &BTreeMap<String, String>) -> String {
    values
        .iter()
        .map(|(key, value)| format!("{}\t{}\n", escape(key), escape(value)))
        .collect()
}

fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(key, value)| (unescape(key), unescape(value)))
        .collect()
}

#[cfg(test)]
#[path = "preferences.test.rs"]
mod tests;
