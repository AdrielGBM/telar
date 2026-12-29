//! What the workshop remembers between runs: the selection, the view, the sidebar groups left open, the pane sizes, the canvas toolbar's settings and whether a play runs as its canvas mounts, each a [`Stored`] under a `workshop.*` key, and what the framework keeps of the workshop itself: the devtools overlay's `telar_devtools.*` keys and the renderer a person switched to.
//!
//! The workshop installs a store of its own, which keeps those keys where its target keeps things — `<workspace>/.telar/workshop/state` on the desktop, the page's `localStorage` in a browser — and every other key in memory: a preview's own preferences last the run and no longer. Edited args are never stored; they live in memory, and in the workshop's address.

use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::de::DeserializeOwned;
use telar::{MemoryStore, PreferenceStore, Stored};

use crate::settings::CanvasSettings;
use crate::state::{FoldedViews, PanelPosition, ViewMode};

pub(crate) const SELECTION: Stored<Option<Arc<str>>> = kept("workshop.selection");
pub(crate) const VIEW: Stored<ViewMode> = kept("workshop.view");
pub(crate) const SIDEBAR_EXPANDED: Stored<HashSet<Arc<str>>> = kept("workshop.sidebar.expanded");
pub(crate) const SIDEBAR_WIDTH: Stored<f32> = kept("workshop.sidebar.width");
pub(crate) const SIDEBAR_OPEN: Stored<bool> = kept("workshop.sidebar.open");
pub(crate) const PANEL_SIZE: Stored<f32> = kept("workshop.panel.size");
pub(crate) const PANEL_COLLAPSED: Stored<FoldedViews> = kept("workshop.panel.collapsed");
pub(crate) const PANEL_POSITION: Stored<PanelPosition> = kept("workshop.panel.position");
pub(crate) const CANVAS_SETTINGS: Stored<CanvasSettings> = kept("workshop.canvas.settings");
pub(crate) const PLAY_AUTO_RUN: Stored<bool> = kept("workshop.play.auto_run");

const fn kept<T: DeserializeOwned>(key: &'static str) -> Stored<T> {
    Stored::new(key, 1).migrate(read_unversioned)
}

/// Reads what the workshops before versions kept, which is the JSON alone.
fn read_unversioned<T: DeserializeOwned>(version: Option<u32>, text: &str) -> Option<T> {
    match version {
        None => serde_json::from_str(text).ok(),
        Some(_) => None,
    }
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

/// Installs [`WorkshopStore`] over [`target_store`], or leaves the store there is for a build started some other way than by `cargo telar preview`.
pub(crate) fn install() {
    if let Some(kept) = target_store() {
        telar::set_preference_store(Arc::new(WorkshopStore::keeping(kept)));
    }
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

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "store.test.rs"]
mod tests;
