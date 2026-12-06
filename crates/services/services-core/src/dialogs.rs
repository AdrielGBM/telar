//! The file-picker service: what an app asks for, and the provider a backend installs to answer.

use std::path::PathBuf;
use std::sync::Arc;

/// One entry of a dialog's type filter: a name the user reads and the extensions it accepts.
#[derive(Clone, Debug, Default)]
pub struct FileFilter {
    /// The name the user reads for this group of files, such as "Images".
    pub name: String,
    /// The extensions it accepts, without the leading dot.
    pub extensions: Vec<String>,
}

impl FileFilter {
    /// A filter named `name` accepting `extensions`, given without the leading dot.
    pub fn new(name: impl Into<String>, extensions: &[&str]) -> Self {
        Self {
            name: name.into(),
            extensions: extensions.iter().map(|e| (*e).to_string()).collect(),
        }
    }
}

/// What to ask the OS for. Every field is optional: an empty request opens the platform's default "any file, last directory" dialog.
#[derive(Clone, Debug, Default)]
pub struct FileDialog {
    /// The dialog's window title, or the platform's default for `None`.
    pub title: Option<String>,
    /// The folder the dialog opens in, or the platform's choice for `None`.
    pub directory: Option<PathBuf>,
    /// Pre-filled name, for a save dialog.
    pub file_name: Option<String>,
    /// The type filters offered; empty offers every file.
    pub filters: Vec<FileFilter>,
}

impl FileDialog {
    /// An empty request, which opens the platform's default dialog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the dialog's window title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the folder the dialog opens in.
    pub fn directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.directory = Some(dir.into());
        self
    }

    /// Sets the name a save dialog is pre-filled with.
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// Adds a type filter named `name` accepting `extensions`, given without the leading dot.
    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.filters.push(FileFilter::new(name, extensions));
        self
    }
}

/// The OS file-chooser, as the vocabulary crate sees it.
///
/// Every method BLOCKS until the user answers, which is why the whole trait is `Send + Sync`: the caller runs it on a worker thread and takes the answer back on the UI thread. Nothing here touches the event loop, so a backend is free to be a portal call, a native panel, or a stub in a test.
pub trait FileDialogs: Send + Sync + 'static {
    /// Asks for one existing file; `None` when the user cancels.
    fn open_file(&self, request: FileDialog) -> Option<PathBuf>;
    /// Asks for any number of existing files; empty when the user cancels.
    fn open_files(&self, request: FileDialog) -> Vec<PathBuf>;
    /// Asks where to save a file; `None` when the user cancels.
    fn save_file(&self, request: FileDialog) -> Option<PathBuf>;
    /// Asks for a folder; `None` when the user cancels.
    fn pick_folder(&self, request: FileDialog) -> Option<PathBuf>;
}

reactive_local::released_slot! {
    static DIALOGS: Arc<dyn FileDialogs>;
}

/// Installs the backend the app's dialogs go through. The desktop runner calls this at startup; a test or a headless build can install a stub instead. The first call wins.
pub fn set_file_dialogs(provider: Arc<dyn FileDialogs>) {
    DIALOGS.set_first(provider);
}

/// The installed backend, or `None` on a platform with no file chooser (headless, Android today).
pub fn file_dialogs() -> Option<Arc<dyn FileDialogs>> {
    DIALOGS.get()
}
