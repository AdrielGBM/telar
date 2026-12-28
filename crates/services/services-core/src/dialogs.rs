//! The file-picker service: what an app asks for, and the provider a backend installs to answer.

use std::fmt;
use std::path::{Path, PathBuf};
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

/// Where a backend's answer goes: called once, from whichever thread the backend answers on.
pub type Reply<T> = Box<dyn FnOnce(T) + Send>;

/// Where the bytes of a [`PickedFile`] come from: a path on a desktop, a browser's file handle, a content URI on Android.
pub trait PickedSource: Send + Sync + 'static {
    /// Reads the whole file and replies with its bytes. It may block until it can reply, since on a target with threads it is always called off the UI thread, or reply later from wherever the platform answers.
    fn read(&self, reply: Reply<std::io::Result<Vec<u8>>>);

    /// The file's place on this machine's filesystem, where it has one.
    fn path(&self) -> Option<&Path> {
        None
    }
}

/// A file the user picked: its name and size as the platform reports them, and the source its bytes are read from.
///
/// A file need not have a path: a browser hands a handle and Android a content URI, so the bytes are reached through [`read`](Self::read) on every target and the path is there only where the platform has one.
#[derive(Clone)]
pub struct PickedFile {
    name: String,
    size: Option<u64>,
    source: Arc<dyn PickedSource>,
}

impl PickedFile {
    /// A picked file named `name`, of `size` bytes where the platform knows it, read from `source`.
    pub fn new(name: impl Into<String>, size: Option<u64>, source: Arc<dyn PickedSource>) -> Self {
        Self {
            name: name.into(),
            size,
            source,
        }
    }

    /// The file at `path`, named by its last component and sized by its metadata, read from the filesystem.
    pub fn from_path(path: PathBuf) -> Self {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let size = std::fs::metadata(&path).ok().map(|meta| meta.len());
        Self::new(name, size, Arc::new(PathSource(path)))
    }

    /// The file's name, without the folder it is in.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's size in bytes, where the platform reports it.
    pub fn size(&self) -> Option<u64> {
        self.size
    }

    /// The file's place on this machine's filesystem, where it has one.
    pub fn path(&self) -> Option<&Path> {
        self.source.path()
    }

    /// Reads the whole file and replies with its bytes; see [`PickedSource::read`] for where it may block.
    pub fn read(&self, reply: Reply<std::io::Result<Vec<u8>>>) {
        self.source.read(reply);
    }
}

/// Two files are equal when they were picked as one, from the same source under the same name and size; the same file picked twice is two files, since its bytes are not read to tell.
impl PartialEq for PickedFile {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source)
            && self.name == other.name
            && self.size == other.size
    }
}

impl Eq for PickedFile {}

impl fmt::Debug for PickedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PickedFile")
            .field("name", &self.name)
            .field("size", &self.size)
            .field("path", &self.path())
            .finish()
    }
}

struct PathSource(PathBuf);

impl PickedSource for PathSource {
    fn read(&self, reply: Reply<std::io::Result<Vec<u8>>>) {
        reply(std::fs::read(&self.0));
    }

    fn path(&self) -> Option<&Path> {
        Some(&self.0)
    }
}

/// The OS file-chooser, as the vocabulary crate sees it.
///
/// Each method answers through its reply, once. A backend may block before replying, which is why the whole trait is `Send + Sync`: on a target with threads the caller runs it on a worker and takes the answer back on the UI thread. A backend whose platform answers later, a browser's picker or an Android activity, replies from there instead. Nothing here touches the event loop, so a backend is free to be a portal call, a native panel, or a stub in a test.
pub trait FileDialogs: Send + Sync + 'static {
    /// Asks for one existing file, or any number of them when `multiple`; replies with what was picked, empty when the user cancels or the dialog fails.
    fn open(&self, request: FileDialog, multiple: bool, reply: Reply<Vec<PickedFile>>);
    /// Asks for one existing folder; replies with its place on this machine's filesystem, `None` when the user cancels, the dialog fails, or the platform gives folders no such place, as a browser and Android do. The request's filters and file name say nothing of a folder.
    fn open_folder(&self, request: FileDialog, reply: Reply<Option<PathBuf>>);
    /// Asks where to save `contents` and writes them there; replies whether they were written, `false` when the user cancels or the write fails.
    fn save(&self, request: FileDialog, contents: Vec<u8>, reply: Reply<bool>);
}

reactive_local::released_slot! {
    static DIALOGS: Arc<dyn FileDialogs>;
}

/// Installs the backend the app's dialogs go through. The desktop runner calls this at startup; a test or a headless build can install a stub instead. The first call wins.
pub fn set_file_dialogs(provider: Arc<dyn FileDialogs>) {
    DIALOGS.set_first(provider);
}

/// The installed backend, or `None` on a platform with no file chooser (headless, or an Android app whose activity cannot answer one).
pub fn file_dialogs() -> Option<Arc<dyn FileDialogs>> {
    DIALOGS.get()
}

#[cfg(test)]
#[path = "dialogs.test.rs"]
mod tests;
