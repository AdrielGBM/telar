//! The file chooser and the save, through the browser's file input and download link.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use services_core::{FileDialog, FileDialogs, PickedFile, PickedSource, Reply};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const DEFAULT_SAVE_NAME: &str = "download";
const REVOKE_AFTER_MS: i32 = 40_000;

struct Registry {
    next: u64,
    files: BTreeMap<u64, web_sys::File>,
}

// A thread-local rather than a field of the source, because a `web_sys::File` is not `Send` and a source has to be.
reactive_local::dropless_thread_local! {
    static PICKED: ManuallyDrop<RefCell<Registry>> = const {
        ManuallyDrop::new(RefCell::new(Registry { next: 0, files: BTreeMap::new() }))
    };
}

/// Opens files through a detached `<input type="file">` and saves through a detached download link.
///
/// The browser answers in its own time, so both methods reply from the input's events, and a file it hands over is read through its handle: there is no path, and a source holds the file until it is dropped. A browser has no folder to open in and no title to show, so the request's `title` and `directory` are ignored; a save offers `file_name` to the browser, which may still ask the user where to put it or save it straight to its downloads folder, and always replies `true`, since a download link cannot tell whether the user kept the file.
#[derive(Clone, Copy, Default, Debug)]
pub struct WebFileDialogs;

impl WebFileDialogs {
    /// A file-dialog handle; it holds no state of its own.
    pub fn new() -> Self {
        Self
    }
}

struct BrowserFile(u64);

impl BrowserFile {
    fn register(file: web_sys::File) -> Self {
        let id = PICKED.with(|picked| {
            let mut picked = picked.borrow_mut();
            let id = picked.next;
            picked.next += 1;
            picked.files.insert(id, file);
            id
        });
        Self(id)
    }

    fn file(&self) -> Option<web_sys::File> {
        PICKED.with(|picked| picked.borrow().files.get(&self.0).cloned())
    }
}

impl Drop for BrowserFile {
    fn drop(&mut self) {
        PICKED.with(|picked| picked.borrow_mut().files.remove(&self.0));
    }
}

impl PickedSource for BrowserFile {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        let Some(file) = self.file() else {
            reply(Err(io::ErrorKind::NotFound.into()));
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            let bytes = JsFuture::from(file.array_buffer())
                .await
                .map(|buffer| js_sys::Uint8Array::new(&buffer).to_vec())
                .map_err(|error| io::Error::other(format!("{error:?}")));
            reply(bytes);
        });
    }
}

/// The value of an input's `accept` attribute for `request`: each extension of each filter with a leading dot, comma-joined, empty when the request has no filters.
fn accept_of(request: &FileDialog) -> String {
    request
        .filters
        .iter()
        .flat_map(|filter| &filter.extensions)
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(",")
}

struct Pending {
    reply: Reply<Vec<PickedFile>>,
    input: web_sys::HtmlInputElement,
    on_change: Closure<dyn FnMut()>,
    on_cancel: Closure<dyn FnMut()>,
}

fn answer(
    slot: &RefCell<Option<Pending>>,
    picked: impl FnOnce(&web_sys::HtmlInputElement) -> Vec<PickedFile>,
) {
    let Some(pending) = slot.borrow_mut().take() else {
        return;
    };
    let files = picked(&pending.input);
    let _ = pending
        .input
        .remove_event_listener_with_callback("change", pending.on_change.as_ref().unchecked_ref());
    let _ = pending
        .input
        .remove_event_listener_with_callback("cancel", pending.on_cancel.as_ref().unchecked_ref());
    (pending.reply)(files);
    // The closures are still running when this is reached; they are dropped once the event has returned.
    wasm_bindgen_futures::spawn_local(async move {
        drop(pending.on_change);
        drop(pending.on_cancel);
    });
}

fn picked_files(input: &web_sys::HtmlInputElement) -> Vec<PickedFile> {
    let Some(list) = input.files() else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|index| list.get(index))
        .map(|file| {
            let name = file.name();
            let size = file.size() as u64;
            PickedFile::new(name, Some(size), Arc::new(BrowserFile::register(file)))
        })
        .collect()
}

fn file_input(request: &FileDialog, multiple: bool) -> Result<web_sys::HtmlInputElement, JsValue> {
    let input: web_sys::HtmlInputElement = crate::dom::document()
        .create_element("input")?
        .unchecked_into();
    input.set_type("file");
    input.set_multiple(multiple);
    let accept = accept_of(request);
    if !accept.is_empty() {
        input.set_accept(&accept);
    }
    Ok(input)
}

fn listen(input: web_sys::HtmlInputElement, reply: Reply<Vec<PickedFile>>) {
    let slot: Rc<RefCell<Option<Pending>>> = Rc::new(RefCell::new(None));
    let on_change = {
        let slot = slot.clone();
        Closure::<dyn FnMut()>::new(move || answer(&slot, picked_files))
    };
    let on_cancel = {
        let slot = slot.clone();
        Closure::<dyn FnMut()>::new(move || answer(&slot, |_| Vec::new()))
    };
    let listened = input
        .add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref())
        .and_then(|()| {
            input.add_event_listener_with_callback("cancel", on_cancel.as_ref().unchecked_ref())
        });
    *slot.borrow_mut() = Some(Pending {
        reply,
        input: input.clone(),
        on_change,
        on_cancel,
    });
    match listened {
        Ok(()) => input.click(),
        Err(error) => {
            tracing::warn!("the browser would not listen to a file input: {error:?}");
            answer(&slot, |_| Vec::new());
        }
    }
}

fn download(contents: &[u8], file_name: &str) -> Result<(), JsValue> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(contents));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let link: web_sys::HtmlAnchorElement =
        crate::dom::document().create_element("a")?.unchecked_into();
    link.set_href(&url);
    link.set_download(file_name);
    link.click();
    let revoke = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    // Revoked at once, the URL can be gone before the browser has begun reading it, which cancels the download in some browsers.
    crate::dom::window().set_timeout_with_callback_and_timeout_and_arguments_0(
        revoke.unchecked_ref(),
        REVOKE_AFTER_MS,
    )?;
    Ok(())
}

impl FileDialogs for WebFileDialogs {
    fn open(&self, request: FileDialog, multiple: bool, reply: Reply<Vec<PickedFile>>) {
        match file_input(&request, multiple) {
            Ok(input) => listen(input, reply),
            Err(error) => {
                tracing::warn!("the browser could not make a file input: {error:?}");
                reply(Vec::new());
            }
        }
    }

    fn open_folder(&self, _: FileDialog, reply: Reply<Option<PathBuf>>) {
        reply(None);
    }

    fn save(&self, request: FileDialog, contents: Vec<u8>, reply: Reply<bool>) {
        let name = request.file_name.as_deref().unwrap_or(DEFAULT_SAVE_NAME);
        let saved = download(&contents, name)
            .map_err(|error| tracing::warn!("the browser could not start a download: {error:?}"))
            .is_ok();
        reply(saved);
    }
}

#[cfg(test)]
#[path = "dialogs.test.rs"]
mod tests;
