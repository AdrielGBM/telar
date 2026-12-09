//! What the workshop remembers between runs: the selection, the view, the sidebar groups left open, the pane sizes, the canvas toolbar's settings and whether a play runs as its canvas mounts, each under a `workshop.*` key of the preference store, and what the framework keeps of the workshop itself: the devtools overlay's `telar_devtools.*` keys and the renderer a person switched to.
//!
//! The workshop installs a store of its own, which keeps those keys where its target keeps things — `<workspace>/.telar/workshop/state` on the desktop, the page's `localStorage` in a browser — and every other key in memory: a preview's own preferences last the run and no longer. Edited args are never stored; they live in memory, and in the workshop's address.

use std::cell::RefCell;
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use telar::{MemoryStore, PreferenceStore, RwSignal, Timer, effect, hot_signal, run_after};

/// The keys the workshop's state is stored under. Renaming one forgets what it held.
pub(crate) mod keys {
    pub(crate) const SELECTION: &str = "workshop.selection";
    pub(crate) const VIEW: &str = "workshop.view";
    pub(crate) const SIDEBAR_EXPANDED: &str = "workshop.sidebar.expanded";
    pub(crate) const SIDEBAR_WIDTH: &str = "workshop.sidebar.width";
    pub(crate) const SIDEBAR_COLLAPSED: &str = "workshop.sidebar.collapsed";
    pub(crate) const PANEL_SIZE: &str = "workshop.panel.size";
    pub(crate) const PANEL_COLLAPSED: &str = "workshop.panel.collapsed";
    pub(crate) const PANEL_POSITION: &str = "workshop.panel.position";
    pub(crate) const CANVAS_SETTINGS: &str = "workshop.canvas.settings";
    pub(crate) const PLAY_AUTO_RUN: &str = "workshop.play.auto_run";
}

/// A part of the preference store the workshop keeps between runs.
enum Owned {
    /// Every key `<namespace>.*`.
    Namespace(&'static str),
    /// The one key.
    Key(&'static str),
}

impl Owned {
    fn holds(&self, key: &str) -> bool {
        match self {
            Self::Namespace(namespace) => key
                .strip_prefix(namespace)
                .is_some_and(|rest| rest.starts_with('.')),
            Self::Key(kept) => key == *kept,
        }
    }
}

/// What the workshop keeps between runs, the one list of it: its own state, what the devtools overlay it hosts keeps, and the renderer a person switched it to. Everything else is a preview's, kept for the run: a preview's own preferences, and the framework's choices a preview makes for itself, such as a color scheme, must not carry into the next preview or run.
const OWNED: [Owned; 3] = [
    Owned::Namespace("workshop"),
    Owned::Namespace(telar_devtools::PREFERENCE_NAMESPACE),
    Owned::Key(telar::user_preferences::BACKEND_KEY),
];

/// How long the state rests before a change to it is written.
pub(crate) const WRITE_DELAY: Duration = Duration::from_millis(500);

/// The store the workshop installs: the keys of [`OWNED`] where its target keeps them, every other key in memory.
pub(crate) struct WorkshopStore {
    kept: Box<dyn PreferenceStore>,
    memory: MemoryStore,
}

impl WorkshopStore {
    /// The store keeping the keys of [`OWNED`] in `kept`, with what it already holds.
    pub(crate) fn keeping(kept: impl PreferenceStore) -> Self {
        Self {
            kept: Box::new(kept),
            memory: MemoryStore::default(),
        }
    }

    fn holding(&self, key: &str) -> &dyn PreferenceStore {
        match OWNED.iter().any(|owned| owned.holds(key)) {
            true => self.kept.as_ref(),
            false => &self.memory,
        }
    }
}

impl PreferenceStore for WorkshopStore {
    fn get(&self, key: &str) -> Option<String> {
        self.holding(key).get(key)
    }

    fn set(&self, key: &str, value: Option<&str>) {
        self.holding(key).set(key, value);
    }
}

/// Where the workshop of the workspace at `workspace` keeps its state.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn state_file(workspace: &Path) -> PathBuf {
    workspace.join(".telar").join("workshop").join("state")
}

/// Installs [`WorkshopStore`] over [`target_store`], and answers where the workshop keeps its state: there, or nowhere for a build that has no place to keep it, which keeps the store it has and remembers nothing between runs.
pub(crate) fn install() -> Keeper {
    let Some(kept) = target_store() else {
        return Keeper::none();
    };
    let store: Arc<dyn PreferenceStore> = Arc::new(WorkshopStore::keeping(kept));
    telar::set_preference_store(Arc::clone(&store));
    Keeper::in_store(store)
}

/// The state file of the workspace `cargo telar preview` runs from, or `None` for a build started some other way.
#[cfg(not(target_arch = "wasm32"))]
fn target_store() -> Option<telar::FileStore> {
    let workspace = telar::preview::host::workspace_dir()?;
    Some(telar::FileStore::open(state_file(&workspace)))
}

/// The page's `localStorage`, under a name of the workshop's own so the application's keys on the same origin stay apart.
#[cfg(target_arch = "wasm32")]
fn target_store() -> Option<telar::WebStorage> {
    Some(telar::WebStorage::new("telar-workshop"))
}

/// Where a workshop's state is read from as it opens and written to as it changes: the store [`install`] installed, or nothing.
///
/// A change is written once the state has rested for [`WRITE_DELAY`], so a splitter dragged across the window writes the file once rather than on every step; what is still waiting is written when the last handle on it goes, on [`flush`](Self::flush), or, in a browser, as the page is hidden.
#[derive(Clone)]
pub(crate) struct Keeper(Option<Rc<Kept>>);

struct Kept {
    store: Arc<dyn PreferenceStore>,
    waiting: RefCell<BTreeMap<&'static str, Option<String>>>,
    timer: RefCell<Option<Timer>>,
    #[cfg(target_arch = "wasm32")]
    _page_hidden: telar::PageHidden,
}

impl Keeper {
    /// Keeps nothing between runs.
    pub(crate) fn none() -> Self {
        Self(None)
    }

    /// Keeps the state in `store`.
    pub(crate) fn in_store(store: Arc<dyn PreferenceStore>) -> Self {
        Self(Some(Rc::new_cyclic(|_kept: &Weak<Kept>| Kept {
            store,
            waiting: RefCell::default(),
            timer: RefCell::default(),
            #[cfg(target_arch = "wasm32")]
            _page_hidden: flush_when_hidden(_kept.clone()),
        })))
    }

    /// A `@workshop/…` hot signal that is also kept under `key`: a hot reload restores it first, then what was kept, then `default`, and every change is kept again.
    pub(crate) fn kept<T>(&self, hot_key: &str, key: &'static str, default: T) -> RwSignal<T>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let signal = hot_signal(hot_key, self.stored(key).unwrap_or(default));
        self.keep(signal, key);
        signal
    }

    /// What is kept under `key`, when it reads as a `T`, counting what is still waiting to be written.
    pub(crate) fn stored<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let kept = self.0.as_ref()?;
        let text = match kept.waiting.borrow().get(key) {
            Some(waiting) => waiting.clone(),
            None => kept.store.get(key),
        }?;
        serde_json::from_str(&text).ok()
    }

    /// Keeps `signal` under `key` now and whenever it changes, for as long as the owner this is called under lives.
    pub(crate) fn keep<T: Serialize + 'static>(&self, signal: RwSignal<T>, key: &'static str) {
        let Some(kept) = self.0.clone() else {
            return;
        };
        effect(move || {
            let text = signal.with(|value| serde_json::to_string(value).ok());
            kept.wait(key, text);
        });
    }

    /// Writes what is waiting now.
    pub(crate) fn flush(&self) {
        if let Some(kept) = &self.0 {
            kept.flush();
        }
    }
}

/// A page is reloaded or closed without dropping anything, so what is waiting is written as it goes out of view.
#[cfg(target_arch = "wasm32")]
fn flush_when_hidden(kept: Weak<Kept>) -> telar::PageHidden {
    telar::PageHidden::new(move || {
        if let Some(kept) = kept.upgrade() {
            kept.flush();
        }
    })
}

impl Kept {
    fn wait(self: &Rc<Self>, key: &'static str, text: Option<String>) {
        self.waiting.borrow_mut().insert(key, text);
        let kept = Rc::downgrade(self);
        let timer = run_after(WRITE_DELAY, move || {
            if let Some(kept) = kept.upgrade() {
                kept.flush();
            }
        });
        self.timer.replace(Some(timer));
    }

    fn flush(&self) {
        self.timer.take();
        let waiting = std::mem::take(&mut *self.waiting.borrow_mut());
        for (key, text) in waiting {
            self.store.set(key, text.as_deref());
        }
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "store.test.rs"]
mod tests;
