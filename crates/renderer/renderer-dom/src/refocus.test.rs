//! A focused box whose element has to be made again, or put under another parent: the document's focus comes back to it within the frame, and the app is never told it left. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::sync::Arc;

use geometry_core::Rect;
use platform_core::{ConsumedKeys, Delivery, Event, EventHandler, Platform, WindowConfig};
use platform_web::{PageNames, WebPlatform, WebPlatformConfig, WebWindow};
use renderer_core::{DrawCommand, Element, ElementId, Focusable, RenderBackend, Role, Semantics};
use telar_renderer_dom::{DomRenderer, ID_ATTRIBUTE};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const FIRST_PANE: u64 = 1;
const SECOND_PANE: u64 = 2;
const CONTROL: u64 = 3;

thread_local! {
    static RECORDED: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static SURFACE: RefCell<Option<Surface>> = const { RefCell::new(None) };
}

struct Surface {
    host: web_sys::HtmlElement,
    renderer: DomRenderer,
}

struct Recorder;

impl EventHandler<WebWindow> for Recorder {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        RECORDED.with(|recorded| recorded.borrow_mut().push(event));
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn mount() {
    if SURFACE.with(|surface| surface.borrow().is_some()) {
        return;
    }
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
    let config = WebPlatformConfig {
        host: None,
        autofocus: false,
        owns_gestures: true,
        holds_finger: || false,
        owns_scroll: true,
        owns_context_menu: false,
        owns_keyboard: false,
        delivery: Delivery::Document,
        location: None,
        page: PageNames::default(),
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Recorder)
        .expect("the platform mounted");
    let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    SURFACE.with(|surface| *surface.borrow_mut() = Some(Surface { host, renderer }));
}

fn pane(id: u64) -> Element {
    Element::new(
        ElementId(id),
        Semantics::group(),
        "width:100px",
        Rect::new(0.0, 0.0, 100.0, 40.0),
    )
}

fn control(role: Role) -> Element {
    let semantics = Semantics::of(role)
        .in_state(true, None, false)
        .focusable(Focusable {
            tab_stop: true,
            consumes: ConsumedKeys::EMPTY,
        });
    Element::new(
        ElementId(CONTROL),
        semantics,
        "width:100px;height:20px",
        Rect::new(0.0, 0.0, 100.0, 20.0),
    )
}

/// Two panes, with the focused control in `holder` as a `role`.
fn render(holder: u64, role: Role) {
    mount();
    let mut commands = Vec::new();
    for id in [FIRST_PANE, SECOND_PANE] {
        commands.push(DrawCommand::PushElement {
            element: Arc::new(pane(id)),
        });
        if id == holder {
            commands.push(DrawCommand::PushElement {
                element: Arc::new(control(role.clone())),
            });
            commands.push(DrawCommand::PopElement);
        }
        commands.push(DrawCommand::PopElement);
    }
    SURFACE.with(|surface| {
        let mut surface = surface.borrow_mut();
        let surface = surface.as_mut().expect("mounted");
        surface
            .renderer
            .render_frame(&commands, None)
            .expect("the frame reconciled");
    });
}

fn control_element() -> web_sys::Element {
    let host = SURFACE.with(|surface| surface.borrow().as_ref().expect("mounted").host.clone());
    host.query_selector(&format!("[{ID_ATTRIBUTE}=\"{CONTROL}\"]"))
        .expect("a valid selector")
        .expect("the control is in the document")
}

async fn next_frames() {
    for _ in 0..2 {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            let _ = web_sys::window()
                .expect("a window")
                .request_animation_frame(&resolve);
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .expect("a window")
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn recorded() -> Vec<Event> {
    RECORDED.with(|recorded| std::mem::take(&mut *recorded.borrow_mut()))
}

/// Renders `before`, then `after`, and checks the control's element holds the document's focus and the app heard nothing of focus leaving.
async fn change_focused_control(before: (u64, Role), after: (u64, Role)) {
    render(before.0, before.1);
    next_frames().await;
    let held = document().active_element().expect("something holds focus");
    assert!(
        held.is_same_node(Some(control_element().as_ref())),
        "the control holds the document's focus before the change"
    );
    recorded();

    render(after.0, after.1);
    next_frames().await;

    let element = control_element();
    let active = document().active_element().expect("something holds focus");
    assert!(
        active.is_same_node(Some(element.as_ref())),
        "the control's element holds the document's focus, not {}",
        active.tag_name()
    );
    let events = recorded();
    assert!(!events.contains(&Event::FocusLeftBoxes), "{events:?}");
    render(0, Role::Group);
    next_frames().await;
    recorded();
}

#[wasm_bindgen_test]
async fn a_focused_box_moved_under_another_parent_keeps_the_documents_focus() {
    change_focused_control((FIRST_PANE, Role::Button), (SECOND_PANE, Role::Button)).await;
}

#[wasm_bindgen_test]
async fn a_focused_box_whose_element_is_replaced_keeps_the_documents_focus() {
    change_focused_control((FIRST_PANE, Role::Button), (FIRST_PANE, Role::ListItem)).await;
}

#[wasm_bindgen_test]
async fn a_focused_box_replaced_under_another_parent_keeps_the_documents_focus() {
    change_focused_control((FIRST_PANE, Role::ListItem), (SECOND_PANE, Role::Button)).await;
}
