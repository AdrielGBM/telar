//! A finger the app holds for a stroke of its own, against a real browser: what scrolls under it stays still, which the browser would otherwise take the finger to pan.

#![cfg(target_arch = "wasm32")]

use std::cell::Cell;

use platform_core::{Event, EventHandler, Platform, WindowConfig};
use telar_platform_web::{WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

thread_local! {
    static HOLDS: Cell<bool> = const { Cell::new(false) };
}

struct Idle;

impl EventHandler<WebWindow> for Idle {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, _event: Event, _at: web_time::Instant, _window: &WebWindow) {}

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

#[wasm_bindgen_test]
fn the_browser_pans_nothing_under_a_finger_the_app_holds() {
    let document = web_sys::window().unwrap().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let config = WebPlatformConfig {
        autofocus: false,
        owns_scroll: true,
        holds_finger: || HOLDS.get(),
        ..WebPlatformConfig::default()
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Idle)
        .expect("the platform mounted");

    let pans = || {
        let init = web_sys::EventInit::new();
        init.set_cancelable(true);
        let moved = web_sys::Event::new_with_event_init_dict("touchmove", &init).unwrap();
        host.dispatch_event(&moved).unwrap()
    };
    assert!(pans());
    HOLDS.set(true);
    assert!(!pans());
}
