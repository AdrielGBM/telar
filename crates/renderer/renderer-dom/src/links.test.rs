//! A box with a destination is a real `<a>`: the browser activates it, and the one plain click that stays in the app is handed back to it rather than reloading the page. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::sync::Arc;

use geometry_core::Rect;
use platform_core::{
    ActivatedBy, Delivery, Destination, Event, EventHandler, FollowedBy, Location, Platform,
    PressCount, WindowConfig, external,
};
use platform_web::{PageNames, WebPlatform, WebPlatformConfig, WebWindow};
use renderer_core::{
    DrawCommand, Element, ElementId, Focusable, Link, RenderBackend, Role, Semantics,
};
use telar_renderer_dom::DomRenderer;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const ROUTE: u64 = 201;
const WEB: u64 = 202;
const MAIL: u64 = 203;
const DISABLED: u64 = 204;
const INVALID_EXTERNAL: u64 = 205;
const BUTTON: u64 = 206;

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

fn link(id: u64, destination: Destination, disabled: bool) -> Element {
    let semantics = Semantics::of(Role::Link(Link::to(destination)))
        .in_state(false, None, disabled)
        .focusable(Focusable {
            tab_stop: !disabled,
            consumes: Role::Link(Link::default()).consumed_keys(),
        });
    Element::new(
        ElementId(id),
        semantics,
        "width:100px;height:20px",
        Rect::new(0.0, 0.0, 100.0, 20.0),
    )
}

/// What a `to:` reads when the runtime value it built (`external(some_runtime_string)`) was rejected: still a link
/// role, but disabled and pointed nowhere, since [`IntoDestination`](platform_core::IntoDestination) flattened
/// the refusal rather than the box carrying a destination it does not have.
fn link_without_a_destination(id: u64) -> Element {
    let semantics = Semantics::of(Role::Link(Link::default()))
        .in_state(false, None, true)
        .focusable(Focusable {
            tab_stop: false,
            consumes: Role::Link(Link::default()).consumed_keys(),
        });
    Element::new(
        ElementId(id),
        semantics,
        "width:100px;height:20px",
        Rect::new(0.0, 0.0, 100.0, 20.0),
    )
}

fn button(id: u64) -> Element {
    Element::new(
        ElementId(id),
        Semantics::of(Role::Button).focusable(Focusable {
            tab_stop: true,
            consumes: Role::Button.consumed_keys(),
        }),
        "width:100px;height:20px",
        Rect::new(0.0, 0.0, 100.0, 20.0),
    )
}

fn render() {
    mount();
    let links = [
        link(
            ROUTE,
            Destination::Route(Location::root().segment("projects").segment("telar")),
            false,
        ),
        link(
            WEB,
            external("https://example.com/").expect("a scheme"),
            false,
        ),
        link(
            MAIL,
            external("mailto:someone@example.com").expect("a scheme"),
            false,
        ),
        link(
            DISABLED,
            Destination::Route(Location::root().segment("nowhere")),
            true,
        ),
        link_without_a_destination(INVALID_EXTERNAL),
        button(BUTTON),
    ];
    let mut commands = Vec::new();
    for element in links {
        commands.push(DrawCommand::PushElement {
            element: Arc::new(element),
        });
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

fn host() -> web_sys::HtmlElement {
    SURFACE.with(|surface| surface.borrow().as_ref().expect("mounted").host.clone())
}

fn anchor(id: u64) -> web_sys::HtmlElement {
    host()
        .query_selector(&format!("[data-telar-focus=\"{id}\"]"))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("link {id} is in the document"))
        .dyn_into()
        .expect("an HTML element")
}

/// Clicks `target` and reports whether the app took the click back from the browser. A listener on the document, which hears the click after the app has, keeps the page from following it whatever the app decided.
fn click(target: &web_sys::HtmlElement, init: &web_sys::MouseEventInit) -> bool {
    activate("click", target, init)
}

/// Clicks `target` with the middle button, as [`click`] does with the primary one.
fn middle_click(target: &web_sys::HtmlElement, init: &web_sys::MouseEventInit) -> bool {
    init.set_button(1);
    activate("auxclick", target, init)
}

fn activate(kind: &str, target: &web_sys::HtmlElement, init: &web_sys::MouseEventInit) -> bool {
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = web_sys::MouseEvent::new_with_mouse_event_init_dict(kind, init).expect("a click");
    let was_prevented = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = was_prevented.clone();
    let stop = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |event: web_sys::Event| {
            seen.set(event.default_prevented());
            event.prevent_default();
        },
    );
    document()
        .add_event_listener_with_callback(kind, stop.as_ref().unchecked_ref())
        .expect("listening");
    target.dispatch_event(&event).expect("dispatched");
    document()
        .remove_event_listener_with_callback(kind, stop.as_ref().unchecked_ref())
        .expect("no longer listening");
    was_prevented.get()
}

fn pointer(kind: &str, target: &web_sys::HtmlElement, x: i32) {
    pointer_of(1, kind, target, x);
}

fn pointer_of(id: i32, kind: &str, target: &web_sys::HtmlElement, x: i32) {
    let init = web_sys::PointerEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    init.set_pointer_id(id);
    init.set_pointer_type("mouse");
    init.set_is_primary(true);
    init.set_buttons(if kind == "pointerup" { 0 } else { 1 });
    init.set_client_x(x);
    init.set_client_y(5);
    let event =
        web_sys::PointerEvent::new_with_event_init_dict(kind, &init).expect("a pointer event");
    target.dispatch_event(&event).expect("dispatched");
}

async fn next_frames() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .expect("a window")
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 50);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn activated() -> Vec<u64> {
    RECORDED.with(|recorded| {
        std::mem::take(&mut *recorded.borrow_mut())
            .into_iter()
            .filter_map(|event| match event {
                Event::BoxActivated { box_id, .. } => Some(box_id.0),
                _ => None,
            })
            .collect()
    })
}

#[wasm_bindgen_test]
fn each_destination_is_an_anchor_with_the_address_a_browser_follows() {
    render();
    let route = anchor(ROUTE);
    assert_eq!(route.tag_name(), "A");
    assert_eq!(
        route.get_attribute("href").as_deref(),
        Some("/projects/telar")
    );
    assert_eq!(route.get_attribute("target"), None);
    assert_eq!(route.get_attribute("rel"), None);

    let web = anchor(WEB);
    assert_eq!(
        web.get_attribute("href").as_deref(),
        Some("https://example.com/")
    );
    assert_eq!(web.get_attribute("target").as_deref(), Some("_blank"));
    assert_eq!(web.get_attribute("rel").as_deref(), Some("noopener"));

    let mail = anchor(MAIL);
    assert_eq!(
        mail.get_attribute("target"),
        None,
        "a mail link opens its handler in place"
    );
    assert_eq!(mail.get_attribute("rel").as_deref(), Some("noopener"));

    assert_eq!(
        anchor(DISABLED).get_attribute("href"),
        None,
        "a disabled link goes nowhere"
    );
    assert_eq!(
        anchor(INVALID_EXTERNAL).get_attribute("href"),
        None,
        "a link whose runtime destination was rejected carries no href"
    );
}

#[wasm_bindgen_test]
async fn a_click_on_a_route_link_is_handed_back_to_the_app_without_the_capture_taking_it() {
    render();
    let route = anchor(ROUTE);
    activated();
    pointer("pointerdown", &route, 5);
    assert!(
        !host().has_pointer_capture(1),
        "a press alone leaves the pointer to what it pressed, so the browser's click still reaches the link"
    );
    pointer("pointerup", &route, 5);
    assert!(click(&route, &web_sys::MouseEventInit::new()));
    next_frames().await;
    assert_eq!(activated(), vec![ROUTE]);
}

fn key(kind: &str, target: &web_sys::HtmlElement) {
    let init = web_sys::KeyboardEventInit::new();
    init.set_bubbles(true);
    init.set_key("Enter");
    let event =
        web_sys::KeyboardEvent::new_with_keyboard_event_init_dict(kind, &init).expect("a key");
    target.dispatch_event(&event).expect("dispatched");
}

/// The count is the browser's own, and a click no press made is the key's the browser is answering or, with none, an assistive technology's.
#[wasm_bindgen_test]
async fn an_activation_is_reported_with_what_made_it_and_the_press_of_a_run_the_browser_counted() {
    render();
    activated();
    for detail in [0, 1, 2] {
        let init = web_sys::MouseEventInit::new();
        init.set_detail(detail);
        click(&anchor(ROUTE), &init);
    }
    key("keydown", &anchor(ROUTE));
    click(&anchor(ROUTE), &web_sys::MouseEventInit::new());
    next_frames().await;
    click(&anchor(ROUTE), &web_sys::MouseEventInit::new());
    next_frames().await;
    let by: Vec<_> = RECORDED.with(|recorded| {
        std::mem::take(&mut *recorded.borrow_mut())
            .into_iter()
            .filter_map(|event| match event {
                Event::BoxActivated { by, .. } => Some(by),
                _ => None,
            })
            .collect()
    });
    assert_eq!(
        by,
        [
            ActivatedBy::Reader,
            ActivatedBy::Pointer(PressCount::ONE),
            ActivatedBy::Pointer(PressCount::TWO),
            ActivatedBy::Key,
            ActivatedBy::Reader,
        ]
    );
}

#[wasm_bindgen_test]
async fn what_the_browser_opens_beside_the_page_is_its_to_follow_and_still_reported() {
    render();
    followed();
    let ctrl = web_sys::MouseEventInit::new();
    ctrl.set_ctrl_key(true);
    assert!(
        !click(&anchor(ROUTE), &ctrl),
        "a new tab is the browser's to open"
    );
    assert!(!middle_click(
        &anchor(ROUTE),
        &web_sys::MouseEventInit::new()
    ));
    assert!(
        !click(&anchor(WEB), &web_sys::MouseEventInit::new()),
        "a web page outside the app opens in a tab of its own"
    );
    assert!(!click(&anchor(DISABLED), &web_sys::MouseEventInit::new()));
    assert!(!click(
        &anchor(INVALID_EXTERNAL),
        &web_sys::MouseEventInit::new()
    ));
    next_frames().await;
    assert_eq!(
        followed(),
        vec![
            (ROUTE, FollowedBy::Surface),
            (ROUTE, FollowedBy::Surface),
            (WEB, FollowedBy::Surface),
        ],
        "the app still runs what each link does; a disabled link is activated by nothing"
    );
}

const PARAGRAPH: u64 = 206;

fn render_paragraph() {
    mount();
    let spans: Arc<[renderer_core::Span]> = Arc::from(vec![
        renderer_core::Span::new(
            9..13,
            renderer_core::Declared::default().with_font_weight(700),
        )
        .linking_to(Destination::Route(Location::root().segment("team"))),
        renderer_core::Span::new(14..19, renderer_core::Declared::default())
            .linking_to(external("https://example.com/").expect("a scheme")),
    ]);
    let commands = [
        DrawCommand::PushElement {
            element: Arc::new(Element::new(
                ElementId(PARAGRAPH),
                Semantics::group(),
                "width:300px;height:20px",
                Rect::new(0.0, 0.0, 300.0, 20.0),
            )),
        },
        DrawCommand::Text {
            text: Arc::from("Meet the team today"),
            spans: Some(spans),
            rect: Rect::new(0.0, 0.0, 300.0, 20.0),
            style: Arc::new(renderer_core::TextStyle::new(
                14.0,
                renderer_core::Color::BLACK,
            )),
        },
        DrawCommand::PopElement,
    ];
    SURFACE.with(|surface| {
        let mut surface = surface.borrow_mut();
        let surface = surface.as_mut().expect("mounted");
        surface
            .renderer
            .render_frame(&commands, None)
            .expect("the frame reconciled");
    });
}

fn run_anchor(run: u32) -> web_sys::HtmlElement {
    host()
        .query_selector(&format!(
            "[data-telar-run-box=\"{PARAGRAPH}\"][data-telar-run=\"{run}\"]"
        ))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("run {run} is in the document"))
        .dyn_into()
        .expect("an HTML element")
}

#[wasm_bindgen_test]
async fn a_link_inside_a_paragraph_is_an_anchor_and_a_plain_click_comes_back_as_its_run() {
    render_paragraph();
    let team = run_anchor(0);
    assert_eq!(team.tag_name(), "A");
    assert_eq!(team.get_attribute("href").as_deref(), Some("/team"));
    assert_eq!(team.text_content().as_deref(), Some("team"));
    assert!(
        team.get_attribute("style")
            .unwrap_or_default()
            .contains("font-weight:700")
    );
    let paragraph = team.parent_element().expect("the paragraph holds it");
    assert_eq!(
        paragraph.text_content().as_deref(),
        Some("Meet the team today")
    );
    assert_eq!(
        run_anchor(1).get_attribute("target").as_deref(),
        Some("_blank")
    );

    RECORDED.with(|recorded| recorded.borrow_mut().clear());
    assert!(click(&team, &web_sys::MouseEventInit::new()));
    next_frames().await;
    let runs: Vec<(u64, u32)> = RECORDED.with(|recorded| {
        std::mem::take(&mut *recorded.borrow_mut())
            .into_iter()
            .filter_map(|event| match event {
                Event::RunActivated { box_id, run, .. } => Some((box_id.0, run)),
                _ => None,
            })
            .collect()
    });
    assert_eq!(runs, vec![(PARAGRAPH, 0)]);
    assert!(
        !click(&run_anchor(1), &web_sys::MouseEventInit::new()),
        "a page opened beside this one is the browser's"
    );
}

fn followed() -> Vec<(u64, FollowedBy)> {
    RECORDED.with(|recorded| {
        std::mem::take(&mut *recorded.borrow_mut())
            .into_iter()
            .filter_map(|event| match event {
                Event::BoxActivated {
                    box_id,
                    followed_by,
                    ..
                } => Some((box_id.0, followed_by)),
                Event::InSurface { event, .. } => match *event {
                    Event::BoxActivated {
                        box_id,
                        followed_by,
                        ..
                    } => Some((box_id.0, followed_by)),
                    Event::RunActivated {
                        box_id,
                        followed_by,
                        ..
                    } => Some((box_id.0, followed_by)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    })
}

#[wasm_bindgen_test]
async fn a_plain_click_on_a_link_the_page_would_follow_in_place_is_the_app_s() {
    render();
    activated();
    assert!(
        click(&anchor(MAIL), &web_sys::MouseEventInit::new()),
        "the app hands it to the system itself"
    );
    next_frames().await;
    assert_eq!(
        followed(),
        vec![(MAIL, FollowedBy::App(platform_core::LinkOpening::InPlace))]
    );
}

const KEEPING: renderer_core::SurfaceKey =
    renderer_core::SurfaceKey(std::num::NonZeroU64::new(31).unwrap());
const KEPT_PARAGRAPH: u64 = 207;

/// The links of [`render`], and a paragraph with a link run, on a surface nested in the frame that keeps the links followed on it.
fn render_keeping() {
    mount();
    let mut commands = vec![DrawCommand::PushSurface {
        surface: KEEPING,
        links: renderer_core::SurfaceLinks::Caught,
    }];
    for element in [
        link(
            ROUTE,
            Destination::Route(Location::root().segment("kept")),
            false,
        ),
        link(
            WEB,
            external("https://example.com/kept").expect("a scheme"),
            false,
        ),
    ] {
        commands.push(DrawCommand::PushElement {
            element: Arc::new(element),
        });
        commands.push(DrawCommand::PopElement);
    }
    commands.extend([
        DrawCommand::PushElement {
            element: Arc::new(Element::new(
                ElementId(KEPT_PARAGRAPH),
                Semantics::group(),
                "width:300px;height:20px",
                Rect::new(0.0, 40.0, 300.0, 20.0),
            )),
        },
        DrawCommand::Text {
            text: Arc::from("Read the docs"),
            spans: Some(Arc::from(vec![
                renderer_core::Span::new(9..13, renderer_core::Declared::default())
                    .linking_to(external("https://example.com/docs").expect("a scheme")),
            ])),
            rect: Rect::new(0.0, 40.0, 300.0, 20.0),
            style: Arc::new(renderer_core::TextStyle::new(
                14.0,
                renderer_core::Color::BLACK,
            )),
        },
        DrawCommand::PopElement,
        DrawCommand::PopSurface,
    ]);
    SURFACE.with(|surface| {
        let mut surface = surface.borrow_mut();
        let surface = surface.as_mut().expect("mounted");
        surface
            .renderer
            .render_frame(&commands, None)
            .expect("the frame reconciled");
    });
}

fn kept(selector: &str) -> web_sys::HtmlElement {
    host()
        .query_selector(selector)
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("{selector} is in the document"))
        .dyn_into()
        .expect("an HTML element")
}

#[wasm_bindgen_test]
async fn no_activation_of_a_link_on_a_surface_that_keeps_its_links_is_left_to_the_browser() {
    render_keeping();
    followed();
    let route = kept(&format!("[data-telar-focus=\"{}-{ROUTE}\"]", KEEPING.0));
    let web = kept(&format!("[data-telar-focus=\"{}-{WEB}\"]", KEEPING.0));
    let run = kept(&format!(
        "[data-telar-run-box=\"{}-{KEPT_PARAGRAPH}\"]",
        KEEPING.0
    ));
    assert_eq!(
        web.get_attribute("target").as_deref(),
        Some("_blank"),
        "the link still says where the browser would open it, for its own menu"
    );
    let ctrl = web_sys::MouseEventInit::new();
    ctrl.set_ctrl_key(true);
    let shift = web_sys::MouseEventInit::new();
    shift.set_shift_key(true);
    assert!(click(&route, &web_sys::MouseEventInit::new()));
    assert!(click(&route, &ctrl));
    assert!(middle_click(&route, &web_sys::MouseEventInit::new()));
    assert!(click(&web, &web_sys::MouseEventInit::new()));
    assert!(click(&web, &shift));
    assert!(click(&run, &web_sys::MouseEventInit::new()));
    assert!(middle_click(&run, &web_sys::MouseEventInit::new()));
    next_frames().await;
    use platform_core::LinkOpening::{Beside, InPlace};
    let (in_place, beside) = (FollowedBy::App(InPlace), FollowedBy::App(Beside));
    assert_eq!(
        followed(),
        vec![
            (ROUTE, in_place),
            (ROUTE, beside),
            (ROUTE, beside),
            (WEB, in_place),
            (WEB, beside),
            (KEPT_PARAGRAPH, in_place),
            (KEPT_PARAGRAPH, beside),
        ]
    );
}

/// What the pointer and the wheel do over a document reaches the app saying the document delivered it, so the app leaves to the `<a>` and to the scrolling box what they already did.
#[wasm_bindgen_test]
async fn a_release_and_a_wheel_over_the_document_say_the_document_delivered_them() {
    render();
    let route = anchor(ROUTE);
    next_frames().await;
    RECORDED.with(|recorded| recorded.borrow_mut().clear());
    pointer("pointerdown", &route, 5);
    pointer("pointerup", &route, 5);
    let wheel = web_sys::WheelEvent::new("wheel").expect("a wheel");
    host().dispatch_event(&wheel).expect("dispatched");
    next_frames().await;
    let delivered: Vec<(&str, Delivery)> = RECORDED.with(|recorded| {
        std::mem::take(&mut *recorded.borrow_mut())
            .into_iter()
            .filter_map(|event| match event {
                Event::PointerReleased { delivery, .. } => Some(("release", delivery)),
                Event::Scrolled { delivery, .. } => Some(("wheel", delivery)),
                _ => None,
            })
            .collect()
    });
    assert_eq!(
        delivered,
        [
            ("release", Delivery::Document),
            ("wheel", Delivery::Document)
        ]
    );
}

#[wasm_bindgen_test]
async fn a_press_no_pointer_and_no_key_made_activates_a_control_that_is_no_link() {
    render();
    activated();
    let button = anchor(BUTTON);
    button.click();
    // What a browser may make up around such a press, which no pointing device is behind.
    pointer_of(-1, "pointerdown", &button, 5);
    pointer_of(-1, "pointerup", &button, 5);
    button.click();
    next_frames().await;
    let events = RECORDED.with(|recorded| std::mem::take(&mut *recorded.borrow_mut()));
    let pressed = Event::BoxActivated {
        box_id: ElementId(BUTTON),
        followed_by: FollowedBy::App(platform_core::LinkOpening::InPlace),
        by: ActivatedBy::Reader,
    };
    assert_eq!(
        events.iter().filter(|event| **event == pressed).count(),
        2,
        "{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::PointerPressed { .. })),
        "no pointer pressed it: {events:?}"
    );
}

#[wasm_bindgen_test]
async fn a_control_that_is_no_link_is_not_activated_again_for_a_press_told_as_input() {
    render();
    next_frames().await;
    activated();
    let button = anchor(BUTTON);
    let counted = web_sys::MouseEventInit::new();
    counted.set_detail(1);
    pointer("pointerdown", &button, 5);
    pointer("pointerup", &button, 5);
    click(&button, &counted);
    pointer("pointerdown", &button, 5);
    pointer("pointerup", &button, 5);
    button.click();
    next_frames().await;
    for kind in ["keydown", "keyup"] {
        key(kind, &button);
        button.click();
        next_frames().await;
    }
    assert_eq!(activated(), Vec::<u64>::new());
}
