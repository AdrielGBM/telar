//! The browser's own submission of a form kept off the document's, which the app answers itself: the browser would load the page again and take the app down with it.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

/// Listens on the host for a form about to be submitted, by an extension or a password manager as much as by a press, and prevents it.
pub(crate) fn keep_submissions(host: &web_sys::HtmlElement) -> Option<SubmissionKeeper> {
    let closure =
        Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| event.prevent_default());
    host.add_event_listener_with_callback("submit", closure.as_ref().unchecked_ref())
        .ok()?;
    Some(SubmissionKeeper {
        host: host.clone(),
        closure,
    })
}

/// The listener on the host, taken off when the reconcile goes.
pub(crate) struct SubmissionKeeper {
    host: web_sys::HtmlElement,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for SubmissionKeeper {
    fn drop(&mut self) {
        let _ = self
            .host
            .remove_event_listener_with_callback("submit", self.closure.as_ref().unchecked_ref());
    }
}
