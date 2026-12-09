//! The browser's own context menu and long-press selection kept off the boxes that answer a long press or a context menu request themselves, so a finger held on one, or a right-click on it, shows the app's menu alone.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::document::MENU_ATTRIBUTE;

/// What the browser does with a press that a box answering it would show over the app's menu: `contextmenu` for a right-click and for a finger held still, `selectstart` for the selection a finger held on text starts. `pointerdown` says which kind of pointer pressed.
const WATCHED: [&str; 3] = ["pointerdown", "contextmenu", "selectstart"];

/// Listens on the host for the browser's answers to a press on a box marked [`MENU_ATTRIBUTE`], and prevents them.
///
/// The menu is the browser's however the box was asked, since the app opens its own on a secondary click and on a long press alike. A selection is kept off only under a finger or a pen: a mouse dragged across the box still selects its text, which no press of the app's answers.
pub(crate) fn keep_menus(host: &web_sys::HtmlElement) -> Option<MenuKeeper> {
    let watched = host.clone();
    let touching = Rc::new(Cell::new(false));
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let kept = match event.type_().as_str() {
            "pointerdown" => {
                if let Some(press) = event.dyn_ref::<web_sys::PointerEvent>() {
                    touching.set(press.pointer_type() != "mouse");
                }
                false
            }
            "contextmenu" => true,
            "selectstart" => touching.get(),
            _ => false,
        };
        if kept && on_menu_box(&watched, &event) {
            event.prevent_default();
        }
    });
    for name in WATCHED {
        host.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())
            .ok()?;
    }
    Some(MenuKeeper {
        host: host.clone(),
        closure,
    })
}

/// Whether `event` happened on a box of the host's marked [`MENU_ATTRIBUTE`], or inside one. A selection starts on the text it selects, which is no element, so its target is read as the element holding it.
fn on_menu_box(host: &web_sys::HtmlElement, event: &web_sys::Event) -> bool {
    let Some(node) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
    else {
        return false;
    };
    let element = match node.dyn_into::<web_sys::Element>() {
        Ok(element) => Some(element),
        Err(node) => node.parent_element(),
    };
    element
        .and_then(|element| {
            element
                .closest(&format!("[{MENU_ATTRIBUTE}]"))
                .ok()
                .flatten()
        })
        .is_some_and(|marked| host.contains(Some(marked.as_ref())))
}

/// The listeners on the host, taken off when the reconcile goes.
pub(crate) struct MenuKeeper {
    host: web_sys::HtmlElement,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for MenuKeeper {
    fn drop(&mut self) {
        for name in WATCHED {
            let _ = self
                .host
                .remove_event_listener_with_callback(name, self.closure.as_ref().unchecked_ref());
        }
    }
}
