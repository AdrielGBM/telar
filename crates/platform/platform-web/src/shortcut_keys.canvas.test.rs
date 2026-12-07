//! Which keys a canvas surface keeps from the page for the app's shortcuts, against a real browser: what the app said its shortcut tables answer, on top of the keys a canvas always keeps.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use platform_core::{
    ChordModifiers, ConsumedKeys, Event, EventHandler, Platform, Window, WindowConfig,
};
use telar_platform_web::{WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

thread_local! {
    static WINDOW: RefCell<Option<WebWindow>> = const { RefCell::new(None) };
}

struct Idle;

impl EventHandler<WebWindow> for Idle {
    fn on_resume(&mut self, window: &WebWindow) -> bool {
        WINDOW.with(|kept| *kept.borrow_mut() = Some(window.clone()));
        true
    }

    fn on_event(&mut self, _event: Event, _window: &WebWindow) {}

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

fn ctrl_prevented(host: &web_sys::HtmlElement, key: &str, code: &str) -> bool {
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(key);
    init.set_code(code);
    init.set_ctrl_key(true);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event =
        web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();
    host.dispatch_event(&event).unwrap();
    let up = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keyup", &init).unwrap();
    host.dispatch_event(&up).unwrap();
    event.default_prevented()
}

#[wasm_bindgen_test]
fn a_canvas_keeps_the_chords_the_app_s_shortcuts_answer_and_no_other() {
    let document = web_sys::window().unwrap().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let config = WebPlatformConfig {
        autofocus: false,
        ..WebPlatformConfig::default()
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Idle)
        .expect("the platform mounted");
    let window = WINDOW.with(|kept| kept.borrow().clone()).expect("resumed");

    assert!(
        !ctrl_prevented(&host, "k", "KeyK"),
        "the page's search until the app answers it"
    );
    window.set_shortcut_keys(ConsumedKeys::character('k').chord(ChordModifiers::CTRL));
    assert!(ctrl_prevented(&host, "k", "KeyK"));
    assert!(
        !ctrl_prevented(&host, "j", "KeyJ"),
        "a chord nobody answers"
    );
}
