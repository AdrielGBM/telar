//! A form on the document never leaves the page: a press on a button inside it submits nothing, and a submission something else asks the browser for goes nowhere. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{DrawCommand, Element, ElementId, RenderBackend, Role, Semantics};
use telar_renderer_dom::DomRenderer;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

struct Mounted {
    host: web_sys::HtmlElement,
    _renderer: DomRenderer,
}

impl Drop for Mounted {
    fn drop(&mut self) {
        self.host.remove();
    }
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn open(id: u64, role: Role) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(id),
            Semantics::of(role),
            "width:100px;height:40px",
            Rect::new(0.0, 0.0, 100.0, 40.0),
        )),
    }
}

fn mount() -> Mounted {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let commands = [
        open(1, Role::Form),
        open(2, Role::Button),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ];
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
    Mounted {
        host,
        _renderer: renderer,
    }
}

fn found<T: JsCast>(mounted: &Mounted, selector: &str) -> T {
    mounted
        .host
        .query_selector(selector)
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("{selector} is in the document"))
        .dyn_into()
        .expect("an element of that kind")
}

#[wasm_bindgen_test]
fn a_press_on_a_button_in_a_form_submits_nothing() {
    let mounted = mount();
    let submitted = Rc::new(Cell::new(false));
    let heard = {
        let submitted = Rc::clone(&submitted);
        Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            // The page the tests run in is the one a submission would leave.
            event.prevent_default();
            submitted.set(true);
        })
    };
    let page = document();
    page.add_event_listener_with_callback("submit", heard.as_ref().unchecked_ref())
        .expect("listening");
    found::<web_sys::HtmlElement>(&mounted, "form button").click();
    page.remove_event_listener_with_callback("submit", heard.as_ref().unchecked_ref())
        .expect("no longer listening");
    assert!(!submitted.get());
}

#[wasm_bindgen_test]
fn a_submission_the_browser_is_asked_for_leaves_the_page_where_it_is() {
    let mounted = mount();
    let init = web_sys::EventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    let submit = web_sys::Event::new_with_event_init_dict("submit", &init).expect("a submit event");
    let goes_on = found::<web_sys::Element>(&mounted, "form")
        .dispatch_event(&submit)
        .expect("dispatched");
    assert!(!goes_on, "the browser would go on to submit the form");
}
