//! A keyed list whose focused row moves: the row keeps the document's focus without losing it for a moment, so a reader is not told of it again over what it was being told, and every row still ends up where the frame put it.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use platform_core::ConsumedKeys;
use renderer_core::{DrawCommand, Element, ElementId, Focusable, RenderBackend, Role, Semantics};
use telar_renderer_dom::{DomRenderer, ID_ATTRIBUTE};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const LIST: u64 = 1;
const ROWS: [u64; 4] = [11, 12, 13, 14];
const INSIDE: u64 = 100;

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn host() -> web_sys::HtmlElement {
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
    host
}

fn focusable(id: u64, role: Role, focused: u64) -> Element {
    let semantics = Semantics::of(role)
        .in_state(id == focused, None, false)
        .focusable(Focusable {
            tab_stop: true,
            consumes: ConsumedKeys::EMPTY,
        });
    Element::new(
        ElementId(id),
        semantics,
        "width:100px;height:20px",
        Rect::new(0.0, 0.0, 100.0, 20.0),
    )
}

fn group(id: u64) -> Element {
    Element::new(
        ElementId(id),
        Semantics::group(),
        "width:100px",
        Rect::new(0.0, 0.0, 100.0, 80.0),
    )
}

fn push(commands: &mut Vec<DrawCommand>, element: Element) {
    commands.push(DrawCommand::PushElement {
        element: Arc::new(element),
    });
}

/// A list of `rows` in that order, with the keyboard on box `focused`. With `nested`, each row is a group holding a button, and the focused box is the button inside the row whose id is `focused - INSIDE`.
fn render(renderer: &mut DomRenderer, rows: &[u64], focused: u64, nested: bool) {
    let mut commands = Vec::new();
    push(&mut commands, group(LIST));
    for &row in rows {
        if nested {
            push(&mut commands, group(row));
            push(
                &mut commands,
                focusable(row + INSIDE, Role::Button, focused),
            );
            commands.push(DrawCommand::PopElement);
        } else {
            push(&mut commands, focusable(row, Role::ListItem, focused));
        }
        commands.push(DrawCommand::PopElement);
    }
    commands.push(DrawCommand::PopElement);
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
}

fn box_element(host: &web_sys::HtmlElement, id: u64) -> web_sys::Element {
    host.query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("box {id} is in the document"))
}

fn rows_in_document(host: &web_sys::HtmlElement) -> Vec<u64> {
    let children = box_element(host, LIST).children();
    (0..children.length())
        .filter_map(|index| children.item(index))
        .filter_map(|child| child.get_attribute(ID_ATTRIBUTE)?.parse().ok())
        .collect()
}

/// Every `focusin` and `focusout` an element hears while this is kept.
struct FocusEvents {
    heard: Rc<RefCell<Vec<String>>>,
    _listeners: [Closure<dyn FnMut(web_sys::Event)>; 2],
}

impl FocusEvents {
    fn on(element: &web_sys::Element) -> Self {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let listeners = ["focusin", "focusout"].map(|kind| {
            let heard = Rc::clone(&heard);
            let listener =
                Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                    heard.borrow_mut().push(event.type_());
                });
            element
                .add_event_listener_with_callback(kind, listener.as_ref().unchecked_ref())
                .expect("the listener went on");
            listener
        });
        Self {
            heard,
            _listeners: listeners,
        }
    }
}

/// Renders `before` with the keyboard on `moved`, then `after`, and checks the focused element went through the move untouched.
fn move_focused_row(before: &[u64], after: &[u64], moved: u64, nested: bool) {
    let host = host();
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let focused = if nested { moved + INSIDE } else { moved };
    render(&mut renderer, before, focused, nested);
    let element = box_element(&host, focused);
    let active = document().active_element().expect("something holds focus");
    assert!(
        active.is_same_node(Some(element.as_ref())),
        "the focused box holds the document's focus before the move"
    );
    let events = FocusEvents::on(&element);

    render(&mut renderer, after, focused, nested);

    let active = document().active_element().expect("something holds focus");
    assert!(
        active.is_same_node(Some(element.as_ref())),
        "the same element still holds focus after the move"
    );
    assert!(
        events.heard.borrow().is_empty(),
        "focus never left it: {:?}",
        events.heard.borrow()
    );
    assert_eq!(rows_in_document(&host), after);
    host.remove();
}

#[wasm_bindgen_test]
fn a_focused_row_moved_to_the_front_keeps_focus() {
    move_focused_row(&ROWS, &[14, 11, 12, 13], 14, false);
}

#[wasm_bindgen_test]
fn a_focused_row_moved_to_the_end_keeps_focus() {
    move_focused_row(&ROWS, &[12, 13, 14, 11], 11, false);
}

#[wasm_bindgen_test]
fn a_focused_row_moved_one_step_up_keeps_focus() {
    move_focused_row(&ROWS, &[11, 13, 12, 14], 13, false);
}

#[wasm_bindgen_test]
fn a_focused_row_moved_one_step_down_keeps_focus() {
    move_focused_row(&ROWS, &[11, 13, 12, 14], 12, false);
}

#[wasm_bindgen_test]
fn a_control_focused_inside_a_moved_row_keeps_focus() {
    move_focused_row(&ROWS, &[13, 11, 12, 14], 13, true);
    move_focused_row(&ROWS, &[12, 13, 14, 11], 11, true);
}

#[wasm_bindgen_test]
fn a_reversed_list_keeps_focus_on_its_focused_row() {
    move_focused_row(&ROWS, &[14, 13, 12, 11], 13, false);
}
