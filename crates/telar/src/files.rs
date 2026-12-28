//! Native file dialogs, and reading the files they pick.
//!
//! A dialog answers when the user does. Where the platform has threads a backend may block until then — a portal round-trip on Linux, a modal panel elsewhere — so each request is made on a worker; in a browser or on Android the picker replies later, from the platform's own callback. Either way what it replies is an [`answer`](reactive_core::answer()) a task of the UI thread waits for, so the callback can write a signal directly, and the frame that follows shows it.
//!
//! A picked file is a [`PickedFile`], not a path: a browser hands a file handle and Android a content URI, so its bytes are reached with [`read_file`] on every target, and [`PickedFile::path`] answers only where the platform has one.
//!
//! A request belongs to the component that made it: once that is gone, its callback never runs. The returned [`Task`] cancels the callback sooner. Neither closes the dialog, whose window is the platform's once it is up.

use std::panic::Location;
use std::path::PathBuf;

use reactive_core::{AnswerSender, Task, answer, spawn_future, spawn_task};
use services_core::file_dialogs;
pub use services_core::{
    FileDialog, FileDialogs, FileFilter, PickedFile, PickedSource, Reply, set_file_dialogs,
};

/// Makes `request` on a worker and hands what it answers to `on_done`. The request is made even once nobody waits for its answer: a save still writes the file.
#[track_caller]
fn ask<T: Send + 'static>(
    request: impl FnOnce(AnswerSender<T>) + Send + 'static,
    on_done: impl FnOnce(T) + 'static,
) -> Task {
    let (sender, answered) = answer();
    spawn_task(move || request(sender), |()| {}).with_origin(Location::caller());
    spawn_future(answered, move |answered| {
        if let Ok(value) = answered {
            on_done(value);
        }
    })
}

/// Asks the installed chooser for one file or, when `multiple`, any number, and delivers what was picked to `on_done` on the UI thread. With no chooser installed (headless) the answer is the empty one, delivered the same way — a caller never has to branch on whether the platform has dialogs.
#[track_caller]
fn open(
    request: FileDialog,
    multiple: bool,
    on_done: impl FnOnce(Vec<PickedFile>) + 'static,
) -> Task {
    ask(
        move |sender| match file_dialogs() {
            Some(dialogs) => {
                dialogs.open(request, multiple, Box::new(move |files| sender.send(files)));
            }
            None => sender.send(Vec::new()),
        },
        on_done,
    )
}

/// Asks for one existing file. `None` means the user canceled.
#[track_caller]
pub fn open_file(request: FileDialog, on_done: impl FnOnce(Option<PickedFile>) + 'static) -> Task {
    open(request, false, move |files| {
        on_done(files.into_iter().next());
    })
}

/// Asks for any number of existing files. An empty vec means the user canceled.
#[track_caller]
pub fn open_files(request: FileDialog, on_done: impl FnOnce(Vec<PickedFile>) + 'static) -> Task {
    open(request, true, on_done)
}

/// Asks for one existing folder, whose [`directory`](FileDialog::directory) is where the dialog opens; the request's filters and file name are not read. `None` means the user canceled, or that the platform gives folders no place on a filesystem, as in a browser and on Android.
#[track_caller]
pub fn open_folder(request: FileDialog, on_done: impl FnOnce(Option<PathBuf>) + 'static) -> Task {
    ask(
        move |sender| match file_dialogs() {
            Some(dialogs) => {
                dialogs.open_folder(request, Box::new(move |folder| sender.send(folder)));
            }
            None => sender.send(None),
        },
        on_done,
    )
}

/// Asks where to save `contents`, confirming an overwrite if the platform does, and writes them there. `false` means the user canceled or the write failed.
#[track_caller]
pub fn save_file(
    request: FileDialog,
    contents: Vec<u8>,
    on_done: impl FnOnce(bool) + 'static,
) -> Task {
    ask(
        move |sender| match file_dialogs() {
            Some(dialogs) => {
                dialogs.save(request, contents, Box::new(move |saved| sender.send(saved)));
            }
            None => sender.send(false),
        },
        on_done,
    )
}

/// Reads the whole of a picked `file` and delivers its bytes, or why they could not be read, to `on_done` on the UI thread.
#[track_caller]
pub fn read_file(
    file: &PickedFile,
    on_done: impl FnOnce(std::io::Result<Vec<u8>>) + 'static,
) -> Task {
    let file = file.clone();
    ask(
        move |sender| file.read(Box::new(move |bytes| sender.send(bytes))),
        on_done,
    )
}

#[cfg(test)]
#[path = "files.test.rs"]
mod tests;
