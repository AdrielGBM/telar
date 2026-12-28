//! A pointer the browser takes back, for a gesture or a drag of its own, against a real browser: what it held is let go of, and nothing is pressed by it.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use platform_core::{Event, EventHandler, Platform, WindowConfig};
use telar_platform_web::{WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::JsCast;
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
        let heard = match event {
            Event::PointerPressed { .. } => "pressed",
            Event::PointerReleased { .. } => "released",
            Event::CursorLeft => "left",
            _ => return,
        };
        HEARD.with(|events| events.borrow_mut().push(heard));
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

fn pointer(kind: &str, host: &web_sys::HtmlElement) {
    let init = web_sys::PointerEventInit::new();
    init.set_bubbles(true);
    init.set_pointer_id(1);
    init.set_pointer_type("touch");
    let event = web_sys::PointerEvent::new_with_event_init_dict(kind, &init).unwrap();
    host.dispatch_event(&event).unwrap();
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
async fn a_pointer_taken_back_leaves_what_it_pressed_before_it_lets_go() {
    let document = web_sys::window().unwrap().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let config = WebPlatformConfig {
        autofocus: false,
        ..WebPlatformConfig::default()
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Recorder)
        .expect("the platform mounted");

    pointer("pointerdown", &host);
    pointer("pointercancel", &host);
    next_turn().await;

    let heard = HEARD.with(|events| events.borrow().clone());
    assert_eq!(heard, ["pressed", "left", "released"]);
}
