//! What the browser would begin of its own by a stroke in a box a mouse drags, kept off it, so the stroke stays the app's from the press to the release: the drag of a link or a picture, and a selection from anywhere but words.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::document::DRAG_ATTRIBUTE;
use crate::selected::is_on_words;

type Listener = Closure<dyn FnMut(web_sys::Event)>;

/// Listens on the host for what the browser starts of its own inside a box marked [`DRAG_ATTRIBUTE`], and prevents it: a link or a picture dragged out would cancel the pointer the app is dragging the box with, and a selection begun beside the words would sweep over them as the box moves. A stroke that begins on words is the text's, which the document selects.
pub(crate) fn keep_drags(host: &web_sys::HtmlElement) -> Option<DragKeeper> {
    let pressed: Rc<RefCell<Option<web_sys::Element>>> = Rc::default();
    let lands = {
        let pressed = Rc::clone(&pressed);
        Listener::new(move |event: web_sys::Event| {
            pressed.replace(target_of(&event));
        })
    };
    let ends = {
        let pressed = Rc::clone(&pressed);
        Listener::new(move |_: web_sys::Event| {
            pressed.take();
        })
    };
    let drags = {
        let host = host.clone();
        Listener::new(move |event: web_sys::Event| {
            if target_of(&event).is_some_and(|target| is_dragged(&host, &target)) {
                event.prevent_default();
            }
        })
    };
    let selects = {
        let host = host.clone();
        Listener::new(move |event: web_sys::Event| {
            let is_beside_words = pressed
                .borrow()
                .as_ref()
                .is_some_and(|pressed| is_dragged(&host, pressed) && !is_on_words(pressed));
            if is_beside_words {
                event.prevent_default();
                let_go_of_selection();
            }
        })
    };
    let listeners: [(&[&str], Listener); 4] = [
        (&["pointerdown"], lands),
        (&["pointerup", "pointercancel"], ends),
        (&["dragstart"], drags),
        (&["selectstart"], selects),
    ];
    for (names, listener) in &listeners {
        for name in *names {
            host.add_event_listener_with_callback_and_bool(
                name,
                listener.as_ref().unchecked_ref(),
                true,
            )
            .ok()?;
        }
    }
    Some(DragKeeper {
        host: host.clone(),
        listeners,
    })
}

fn target_of(event: &web_sys::Event) -> Option<web_sys::Element> {
    let target: web_sys::Node = event.target()?.dyn_into().ok()?;
    match target.dyn_into::<web_sys::Element>() {
        Ok(element) => Some(element),
        Err(node) => node.parent_element(),
    }
}

/// Whether `element` is in a box of the app a mouse drags.
fn is_dragged(host: &web_sys::HtmlElement, element: &web_sys::Element) -> bool {
    let marked = element.closest(&format!("[{DRAG_ATTRIBUTE}]")).ok();
    marked
        .flatten()
        .is_some_and(|marked| host.contains(Some(&marked)))
}

/// Lets go of what is selected, as a press off the text does: a browser kept from starting a selection leaves the last one.
fn let_go_of_selection() {
    let selection = web_sys::window().and_then(|window| window.get_selection().ok().flatten());
    if let Some(selection) = selection {
        let _ = selection.remove_all_ranges();
    }
}

/// The listeners on the host, taken off when the reconcile goes.
pub(crate) struct DragKeeper {
    host: web_sys::HtmlElement,
    listeners: [(&'static [&'static str], Listener); 4],
}

impl Drop for DragKeeper {
    fn drop(&mut self) {
        for (names, listener) in &self.listeners {
            for name in *names {
                let _ = self.host.remove_event_listener_with_callback_and_bool(
                    name,
                    listener.as_ref().unchecked_ref(),
                    true,
                );
            }
        }
    }
}
