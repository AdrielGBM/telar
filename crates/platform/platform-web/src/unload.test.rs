//! When the browser asks before it leaves the page, against a real one. Needs one, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use platform_core::Window;
use telar_platform_web::WebWindow;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Whether a page about to be left asks first.
fn asks() -> bool {
    let window = web_sys::window().unwrap();
    let leaving = window.document().unwrap().create_event("Event").unwrap();
    leaving.init_event_with_bubbles_and_cancelable("beforeunload", false, true);
    !window.dispatch_event(&leaving).unwrap()
}

#[wasm_bindgen_test]
fn the_browser_asks_only_while_there_is_work_to_lose() {
    let body = web_sys::window().unwrap().document().unwrap().body();
    let window = WebWindow::new(body.unwrap());
    assert!(!asks());
    window.hold_unload(true);
    assert!(asks());
    window.hold_unload(false);
    assert!(!asks());

    window.hold_unload(true);
    drop(window);
    assert!(!asks(), "nor once the app has gone");
}
