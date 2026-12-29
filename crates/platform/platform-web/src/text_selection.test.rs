//! Text the browser selects by a drag over it, against a real browser: the pointer is left to the selection, and its release still reaches the app.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use platform_core::{Event, EventHandler, Platform, WindowConfig};
use telar_platform_web::{WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

thread_local! {
    static HEARD: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

struct Recorder;

impl EventHandler<WebWindow> for Recorder {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        match event {
            Event::PointerPressed { .. } => note("pressed"),
            Event::PointerReleased { .. } => note("released"),
            _ => {}
        }
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

fn note(what: &'static str) {
    HEARD.with(|heard| heard.borrow_mut().push(what));
}

fn heard() -> Vec<&'static str> {
    HEARD.with(|heard| heard.borrow_mut().drain(..).collect())
}

/// Dispatches the pointer event `kind` at `x` on `target`, the one a mouse makes.
fn pointer(kind: &str, target: &web_sys::EventTarget, x: i32) {
    let init = web_sys::PointerEventInit::new();
    init.set_bubbles(true);
    init.set_pointer_id(1);
    init.set_pointer_type("mouse");
    init.set_client_x(x);
    let event = web_sys::PointerEvent::new_with_event_init_dict(kind, &init).unwrap();
    target.dispatch_event(&event).unwrap();
}

async fn next_turn() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 100);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[wasm_bindgen_test]
async fn a_drag_that_selects_text_is_the_browser_s_until_it_is_let_go_of() {
    let document = web_sys::window().unwrap().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    // A made-up pointer cannot be captured, so what the host is asked is what tells.
    for asked in ["setPointerCapture", "releasePointerCapture"] {
        let noted = match asked {
            "setPointerCapture" => "captured",
            _ => "let go",
        };
        let notes = Closure::<dyn FnMut()>::new(move || note(noted));
        js_sys::Reflect::set(&host, &asked.into(), notes.as_ref()).unwrap();
        notes.forget();
    }
    let config = WebPlatformConfig {
        autofocus: false,
        ..WebPlatformConfig::default()
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Recorder)
        .expect("the platform mounted");
    let selects = || {
        let init = web_sys::EventInit::new();
        init.set_bubbles(true);
        let event = web_sys::Event::new_with_event_init_dict("selectstart", &init).unwrap();
        host.dispatch_event(&event).unwrap();
    };

    pointer("pointerdown", &host, 0);
    pointer("pointermove", &host, 80);
    assert_eq!(heard(), ["captured"], "a drag of the app's");
    selects();
    assert_eq!(heard(), ["let go"], "a selection that begins late");
    pointer("pointermove", &host, 120);
    assert_eq!(heard(), [""; 0]);
    pointer("pointerup", &host, 120);
    next_turn().await;
    heard();

    pointer("pointerdown", &host, 0);
    selects();
    pointer("pointermove", &host, 80);
    pointer("pointerup", &document.body().unwrap(), 80);
    pointer("pointerup", &document.body().unwrap(), 80);
    next_turn().await;
    let heard = heard();
    assert!(!heard.contains(&"captured"), "{heard:?}");
    let told: Vec<_> = heard.into_iter().filter(|what| *what != "let go").collect();
    assert_eq!(told, ["pressed", "released"], "let go of outside the app");
}
