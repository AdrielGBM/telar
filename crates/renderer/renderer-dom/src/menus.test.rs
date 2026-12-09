//! A box the app answers a long press or a context menu request on keeps the browser's own menu, and the selection a finger held on it would start, off it; every other box leaves them to the browser. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{DrawCommand, Element, ElementId, RenderBackend, Semantics};
use telar_renderer_dom::DomRenderer;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const MENU: &str = "Asks for a menu";
const PLAIN: &str = "Plain";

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

fn named(id: u64, name: &str, owns_context_menu: bool) -> DrawCommand {
    let mut semantics = Semantics::group();
    semantics.label = Some(name.into());
    let element = Element::new(
        ElementId(id),
        semantics,
        "width:100px;height:40px",
        Rect::new(0.0, 0.0, 100.0, 40.0),
    )
    .with_context_menu(owns_context_menu);
    DrawCommand::PushElement {
        element: Arc::new(element),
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
        named(1, MENU, true),
        DrawCommand::PopElement,
        named(2, PLAIN, false),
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

fn box_named(mounted: &Mounted, name: &str) -> web_sys::Element {
    mounted
        .host
        .query_selector(&format!("[aria-label=\"{name}\"]"))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("{name} is in the document"))
}

/// Text inside `element`, where a selection starts.
fn text_in(element: &web_sys::Element) -> web_sys::Node {
    let text = document().create_text_node("Words");
    element
        .append_child(text.as_ref())
        .expect("the text went in")
}

/// Fires `kind` at `target` as the browser does, and reports whether the browser would still do what it does for it.
fn browser_answers(kind: &str, target: &web_sys::Node) -> bool {
    let init = web_sys::EventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = web_sys::Event::new_with_event_init_dict(kind, &init).expect("an event");
    target.dispatch_event(&event).expect("dispatched")
}

fn pressed_with(pointer: &str, target: &web_sys::Element) {
    let init = web_sys::PointerEventInit::new();
    init.set_bubbles(true);
    init.set_pointer_type(pointer);
    let event = web_sys::PointerEvent::new_with_event_init_dict("pointerdown", &init)
        .expect("a pointer event");
    target.dispatch_event(&event).expect("dispatched");
}

#[wasm_bindgen_test]
fn the_browser_menu_stays_off_a_box_that_asks_for_its_own_and_on_every_other() {
    let mounted = mount();
    let menu = box_named(&mounted, MENU);
    let plain = box_named(&mounted, PLAIN);
    for pointer in ["touch", "mouse"] {
        pressed_with(pointer, &menu);
        assert!(
            !browser_answers("contextmenu", &menu),
            "{pointer}: the app's menu alone"
        );
        assert!(
            !browser_answers("contextmenu", &text_in(&menu)),
            "{pointer}: inside it too"
        );
        pressed_with(pointer, &plain);
        assert!(
            browser_answers("contextmenu", &plain),
            "{pointer}: the browser's menu where the app has none"
        );
    }
}

#[wasm_bindgen_test]
fn a_finger_held_on_a_box_that_asks_for_a_menu_selects_nothing_and_a_mouse_still_selects() {
    let mounted = mount();
    let menu = box_named(&mounted, MENU);
    let plain = box_named(&mounted, PLAIN);
    let words = text_in(&menu);

    pressed_with("touch", &menu);
    assert!(!browser_answers("selectstart", &words), "a finger");
    pressed_with("pen", &menu);
    assert!(!browser_answers("selectstart", &words), "a pen");
    pressed_with("mouse", &menu);
    assert!(browser_answers("selectstart", &words), "a mouse");

    pressed_with("touch", &plain);
    assert!(
        browser_answers("selectstart", &text_in(&plain)),
        "a finger on a box the app answers no long press on"
    );
}
