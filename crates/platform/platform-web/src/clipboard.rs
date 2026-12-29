//! The system clipboard, through the browser's asynchronous one.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use services_core::{Clipboard, ClipboardContent};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

// A thread-local rather than a field, so the clipboard is a unit struct and satisfies the `Send + Sync` the service is declared with — which on a single-threaded target means nothing, but has to be true for the type to be installed at all.
reactive_local::dropless_thread_local! {
    static CACHED: ManuallyDrop<RefCell<Option<String>>> = const { ManuallyDrop::new(RefCell::new(None)) };
    // What the copy the browser is making carries, until the app writes to it.
    static COPYING: ManuallyDrop<RefCell<Option<web_sys::DataTransfer>>> = const { ManuallyDrop::new(RefCell::new(None)) };
}

/// Reads and writes the clipboard through `navigator.clipboard`.
///
/// That API is asynchronous and Telar's is not, which is a real gap rather than a detail to paper over: a read is started when it is asked for and its answer is available to the *next* read. In practice the widget that pastes has already been handed what the browser gave the page — a paste gesture delivers its text through the event, not through a poll — and this covers the rest: what the app itself copied reads back immediately, and a foreign copy arrives one gesture late rather than never. A copy the browser itself makes is answered before it is over ([`copying`]).
#[derive(Clone, Copy, Default, Debug)]
pub struct WebClipboard;

impl WebClipboard {
    /// A clipboard handle; it holds no state of its own.
    pub fn new() -> Self {
        Self
    }
}

fn clipboard() -> web_sys::Clipboard {
    crate::dom::window().navigator().clipboard()
}

/// Runs `answer` while the browser makes the copy `event` tells of, whose place what the app puts on the clipboard meanwhile takes. A copy is only the page's to fill while its event lasts, on a page the browser does not trust with the clipboard as on any other.
pub(crate) fn copying(event: &web_sys::Event, answer: impl FnOnce()) {
    let carries = event
        .dyn_ref::<web_sys::ClipboardEvent>()
        .and_then(web_sys::ClipboardEvent::clipboard_data);
    let Some(carries) = carries else {
        return;
    };
    COPYING.with(|copying| *copying.borrow_mut() = Some(carries));
    answer();
    if COPYING.with(|copying| copying.take()).is_none() {
        event.prevent_default();
    }
}

const PLAIN: &str = "text/plain";
const HTML: &str = "text/html";

/// One thing for the clipboard to hold, said in plain text and in HTML.
fn both_versions(text: &str, html: &str) -> Result<web_sys::ClipboardItem, JsValue> {
    let versions = js_sys::Object::new();
    for (kind, said) in [(PLAIN, text), (HTML, html)] {
        let options = web_sys::BlobPropertyBag::new();
        options.set_type(kind);
        let parts = js_sys::Array::of1(&JsValue::from_str(said));
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)?;
        js_sys::Reflect::set(&versions, &JsValue::from_str(kind), &blob)?;
    }
    web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&versions)
}

fn start_read() {
    let promise = clipboard().read_text();
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(value) = JsFuture::from(promise).await
            && let Some(text) = value.as_string()
        {
            CACHED.with(|cached| *cached.borrow_mut() = Some(text));
        }
    });
}

impl Clipboard for WebClipboard {
    fn text(&self) -> Option<String> {
        // Start the next read before answering with the last: the answer is always one gesture behind, and not starting one would leave it behind forever.
        start_read();
        CACHED.with(|cached| cached.borrow().clone())
    }

    fn reads_on_demand(&self) -> bool {
        false
    }

    fn put(&self, content: &ClipboardContent) {
        let ClipboardContent { text, formatted } = content;
        CACHED.with(|cached| *cached.borrow_mut() = Some(text.clone()));
        if let Some(carries) = COPYING.with(|copying| copying.take()) {
            let _ = carries.set_data(PLAIN, text);
            if let Some(formatted) = formatted {
                let _ = carries.set_data(HTML, formatted.html());
            }
            return;
        }
        // A browser with no `ClipboardItem`, or one that refuses it, takes the plain text.
        let both = formatted
            .as_ref()
            .and_then(|formatted| both_versions(text, formatted.html()).ok());
        let promise = match both {
            Some(item) => clipboard().write(&js_sys::Array::of1(&item)),
            None => clipboard().write_text(text),
        };
        wasm_bindgen_futures::spawn_local(async move {
            let _ = JsFuture::from(promise).await;
        });
    }
}
