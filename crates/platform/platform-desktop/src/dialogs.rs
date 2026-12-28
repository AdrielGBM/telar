//! Native file pickers, behind the shared service trait.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use services_core::{FileDialog, FileDialogs, PickedFile, Reply};

/// The OS file chooser, via `rfd`: the XDG portal on Linux, the native panel on macOS and Windows.
pub struct DesktopFileDialogs;

impl DesktopFileDialogs {
    /// Installs this backend as the process's file chooser. Called by the desktop runner at startup.
    pub fn install() {
        services_core::set_file_dialogs(Arc::new(DesktopFileDialogs));
    }
}

fn build(request: FileDialog) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new();
    if let Some(title) = request.title {
        dialog = dialog.set_title(title);
    }
    if let Some(dir) = request.directory {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = request.file_name {
        dialog = dialog.set_file_name(name);
    }
    for filter in request.filters {
        let extensions: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(filter.name, &extensions);
    }
    dialog
}

impl FileDialogs for DesktopFileDialogs {
    fn open(&self, request: FileDialog, multiple: bool, reply: Reply<Vec<PickedFile>>) {
        let dialog = build(request);
        let paths = if multiple {
            dialog.pick_files().unwrap_or_default()
        } else {
            dialog.pick_file().into_iter().collect()
        };
        reply(paths.into_iter().map(PickedFile::from_path).collect());
    }

    fn open_folder(&self, request: FileDialog, reply: Reply<Option<PathBuf>>) {
        reply(build(request).pick_folder());
    }

    fn save(&self, request: FileDialog, contents: Vec<u8>, reply: Reply<bool>) {
        let saved = build(request)
            .save_file()
            .is_some_and(|path| write(&path, &contents));
        reply(saved);
    }
}

fn write(path: &Path, contents: &[u8]) -> bool {
    std::fs::write(path, contents)
        .inspect_err(|error| tracing::warn!("could not save {}: {error}", path.display()))
        .is_ok()
}
