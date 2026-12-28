//! Whose a stroke on selectable text is in a document, which selects it itself: a link around the text follows only a click that selects nothing and lets nothing go, and a box a mouse drags starts no selection but on words. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::sync::{Arc, Mutex};

use geometry_core::Rect;
use platform_core::{Destination, Event, Location};
use renderer_core::{
    Color, DrawCommand, Element, ElementId, Focusable, Link, RenderBackend, Role, Selecting,
    Semantics, TextStyle,
};
use telar_renderer_dom::{DomRenderer, ID_ATTRIBUTE};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const AROUND: u64 = 1;
const BLOCK: u64 = 2;
const WORDS: u64 = 3;

static POSTED: Mutex<Vec<Event>> = Mutex::new(Vec::new());

/// A page of one box, `around`, holding a selectable block of one paragraph.
struct Page {
    host: web_sys::HtmlElement,
    _renderer: DomRenderer,
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn boxed(id: u64, semantics: Semantics) -> Element {
    let rect = Rect::new(0.0, 0.0, 300.0, 40.0);
    Element::new(ElementId(id), semantics, "", rect)
}

impl Page {
    fn new(around: Element) -> Self {
        platform_core::set_event_sink(Arc::new(|event| {
            POSTED
                .lock()
                .expect("no test panicked holding it")
                .push(event);
        }));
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
        let push = |element: Element| DrawCommand::PushElement {
            element: Arc::new(element),
        };
        let frame = [
            push(around),
            push(boxed(BLOCK, Semantics::group()).with_selecting(Selecting::Text)),
            push(boxed(WORDS, Semantics::group())),
            DrawCommand::Text {
                text: Arc::from("Some words"),
                spans: None,
                rect: Rect::new(0.0, 0.0, 300.0, 40.0),
                style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
            },
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ];
        renderer
            .render_frame(&frame, None)
            .expect("the frame reconciled");
        let page = Self {
            host,
            _renderer: renderer,
        };
        page.select(false);
        page.followed();
        page
    }

    fn in_a_link() -> Self {
        let link = Link::to(Destination::from(Location::from_segments(["projects"])));
        let role = Role::Link(link);
        let consumes = role.consumed_keys();
        Self::new(boxed(
            AROUND,
            Semantics::of(role).focusable(Focusable {
                tab_stop: true,
                consumes,
            }),
        ))
    }

    fn at(&self, id: u64) -> web_sys::HtmlElement {
        self.host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
            .expect("a valid selector")
            .expect("the box is in the page")
            .dyn_into()
            .expect("an HTML element")
    }

    /// The document selecting the paragraph's words, or letting go of what it selected.
    fn select(&self, takes: bool) {
        let selection = selection();
        selection.remove_all_ranges().expect("nothing is selected");
        if takes {
            selection
                .select_all_children(&self.at(WORDS))
                .expect("the words are selected");
        }
    }

    /// A press by the mouse on the box `id`.
    fn press(&self, id: u64) {
        let init = web_sys::PointerEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        init.set_pointer_id(1);
        init.set_pointer_type("mouse");
        let press = web_sys::PointerEvent::new_with_event_init_dict("pointerdown", &init)
            .expect("a pointer event");
        self.at(id).dispatch_event(&press).expect("dispatched");
    }

    /// The click of the box `id` a browser makes: `count` presses in a row by the pointer, or none by the keyboard.
    fn click(&self, id: u64, count: i32) {
        let init = web_sys::MouseEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        init.set_detail(count);
        let click =
            web_sys::MouseEvent::new_with_mouse_event_init_dict("click", &init).expect("a click");
        self.at(id).dispatch_event(&click).expect("dispatched");
        assert!(click.default_prevented(), "the page itself goes nowhere");
    }

    /// How many times the app was told to follow the link since last asked.
    fn followed(&self) -> usize {
        let posted = std::mem::take(&mut *POSTED.lock().expect("no test panicked holding it"));
        let is_activation = |event: &&Event| matches!(event, Event::BoxActivated { .. });
        posted.iter().filter(is_activation).count()
    }

    /// Whether the browser may start a selection by a stroke that lands on the box `id`.
    fn starts_a_selection_on(&self, id: u64) -> bool {
        self.press(id);
        let init = web_sys::EventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        let start =
            web_sys::Event::new_with_event_init_dict("selectstart", &init).expect("an event");
        self.at(id).dispatch_event(&start).expect("dispatched");
        !start.default_prevented()
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = selection().remove_all_ranges();
        self.host.remove();
    }
}

fn selection() -> web_sys::Selection {
    web_sys::window()
        .expect("a window")
        .get_selection()
        .expect("readable")
        .expect("the page has a selection")
}

#[wasm_bindgen_test]
fn a_link_is_followed_by_a_click_on_its_text_that_selects_nothing() {
    let page = Page::in_a_link();

    page.press(WORDS);
    page.click(WORDS, 1);

    assert_eq!(page.followed(), 1);
}

#[wasm_bindgen_test]
fn a_link_is_not_followed_by_the_stroke_that_selects_its_text() {
    let page = Page::in_a_link();

    page.press(WORDS);
    page.select(true);
    page.click(AROUND, 1);

    assert_eq!(page.followed(), 0);
}

#[wasm_bindgen_test]
fn a_link_is_not_followed_by_the_click_that_lets_go_of_its_text() {
    let page = Page::in_a_link();
    page.select(true);

    page.press(WORDS);
    page.select(false);
    page.click(WORDS, 1);
    assert_eq!(page.followed(), 0);

    page.press(WORDS);
    page.click(WORDS, 1);
    assert_eq!(page.followed(), 1);
}

#[wasm_bindgen_test]
fn a_link_whose_text_is_selected_is_followed_by_the_keyboard_and_by_a_click_beside_the_text() {
    let page = Page::in_a_link();
    page.select(true);

    page.click(AROUND, 0);
    assert_eq!(page.followed(), 1);

    page.press(AROUND);
    page.click(AROUND, 1);
    assert_eq!(page.followed(), 1);
}

#[wasm_bindgen_test]
fn the_browser_drags_a_link_by_anything_but_its_selectable_text() {
    let page = Page::in_a_link();
    let link = page.at(AROUND);
    let is_draggable = || link.draggable();
    assert!(is_draggable());

    page.press(WORDS);
    assert!(!is_draggable());

    page.press(AROUND);
    assert!(is_draggable());
}

#[wasm_bindgen_test]
fn a_box_the_mouse_drags_starts_a_selection_on_words_alone_and_lets_go_of_the_last_beside_them() {
    let page = Page::new(boxed(AROUND, Semantics::group()).dragged_by_mouse(true));
    page.select(true);

    assert!(page.starts_a_selection_on(WORDS));
    assert!(!selection().is_collapsed());

    assert!(!page.starts_a_selection_on(BLOCK));
    assert!(selection().is_collapsed());
}

#[wasm_bindgen_test]
fn a_box_nothing_drags_starts_a_selection_beside_the_words_too() {
    let page = Page::new(boxed(AROUND, Semantics::group()));

    assert!(page.starts_a_selection_on(BLOCK));
}
