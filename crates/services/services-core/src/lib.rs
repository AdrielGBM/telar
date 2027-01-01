//! The ambient services an application reaches for without naming a backend: the clipboard, file dialogs, the per-app directories and opening a URI.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

pub mod app_paths;
pub mod clipboard;
pub mod dialogs;
mod formatted_text;
pub mod guest;
pub mod paths;
pub mod preferences;
#[cfg(feature = "di")]
mod registry;
#[cfg(feature = "di")]
mod scope;
pub mod source;
pub mod uri;
mod wire;

pub use clipboard::{
    Clipboard, ClipboardContent, clipboard, clipboard_reads_on_demand, clipboard_text,
    copy_to_clipboard, set_clipboard,
};
pub use dialogs::{
    FileDialog, FileDialogs, FileFilter, PickedFile, PickedSource, Reply, file_dialogs,
    set_file_dialogs,
};
pub use formatted_text::{FormattedElement, FormattedRun, FormattedText, FormattedWriter};
pub use paths::{AppPathsProvider, NoPaths};
#[cfg(feature = "system-paths")]
pub use paths::{PreviewPaths, SystemPaths};
pub use preferences::{
    FileStore, MemoryStore, PreferenceStore, forget_run_memory, preference_store, read_if_present,
    run_memory, set_preference_store, store_preference, stored_preference,
};
#[cfg(feature = "di")]
pub use registry::ServiceError;
#[cfg(feature = "di")]
pub use scope::{
    AsContext, AsMembership, AsService, Provided, ProvidedKind, Scope, Service, provide,
    use_service, with_service,
};
pub use source::{SourceOpener, open_source, set_source_opener, source_opener};
#[cfg(feature = "system-opener")]
pub use uri::SystemOpener;
pub use uri::{UriOpener, open_beside, open_uri, set_uri_opener, uri_opener};

#[cfg(all(test, feature = "di"))]
#[path = "lib.test.rs"]
mod tests;
