//! The browser's own drag of a link or a picture kept off the boxes whose content a mouse drags, so the drag stays the app's from the press to the release.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::document::DRAG_ATTRIBUTE;

/// Listens on the host for a drag the browser starts of its own inside a box marked [`DRAG_ATTRIBUTE`], and prevents it: a link or a picture dragged out would cancel the pointer the app is scrolling the box with.
pub(crate) fn keep_drags(host: &web_sys::HtmlElement) -> Option<DragKeeper> {
    let watched = host.clone();
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let marked = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| {
                element
                    .closest(&format!("[{DRAG_ATTRIBUTE}]"))
                    .ok()
                    .flatten()
            })
            .is_some_and(|marked| watched.contains(Some(marked.as_ref())));
        if marked {
            event.prevent_default();
        }
    });
    host.add_event_listener_with_callback("dragstart", closure.as_ref().unchecked_ref())
        .ok()?;
    Some(DragKeeper {
        host: host.clone(),
        closure,
    })
}

/// The listener on the host, taken off when the reconcile goes.
pub(crate) struct DragKeeper {
    host: web_sys::HtmlElement,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for DragKeeper {
    fn drop(&mut self) {
        let _ = self.host.remove_event_listener_with_callback(
            "dragstart",
            self.closure.as_ref().unchecked_ref(),
        );
    }
}
