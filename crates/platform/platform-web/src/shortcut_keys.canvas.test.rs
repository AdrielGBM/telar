//! Which keys a canvas surface keeps from the page, against a real browser: the ones a canvas always keeps, and on top of them what the app last reported its focused control keeps and its shortcut tables answer.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use platform_core::{
    ChordModifiers, ConsumedKeys, Event, EventHandler, ModifiersState, Platform,
    SurfaceConsumedKeys, Window, WindowConfig,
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

    fn on_event(&mut self, _event: Event, _at: web_time::Instant, _window: &WebWindow) {}

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

const CTRL: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: true,
    is_alt: false,
    is_meta: false,
};
const META: ModifiersState = ModifiersState {
    is_ctrl: false,
    is_meta: true,
    ..CTRL
};

fn prevented(host: &web_sys::HtmlElement, key: &str, code: &str, held: ModifiersState) -> bool {
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(key);
    init.set_code(code);
    init.set_ctrl_key(held.is_ctrl);
    init.set_meta_key(held.is_meta);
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
fn a_canvas_keeps_what_the_app_reports_its_focused_control_and_its_shortcuts_keep() {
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
        !prevented(&host, "k", "KeyK", CTRL),
        "the page's search until the app answers it"
    );
    assert!(
        !prevented(&host, "ArrowLeft", "ArrowLeft", META),
        "back through the history until a field holding the keyboard keeps it"
    );
    window.set_consumed_keys(SurfaceConsumedKeys {
        commands: ConsumedKeys::character('k').chord(ChordModifiers::CTRL),
        focused: ConsumedKeys::HORIZONTAL_ARROWS.chord(ChordModifiers::META),
    });
    assert!(prevented(&host, "k", "KeyK", CTRL));
    assert!(
        prevented(&host, "ArrowLeft", "ArrowLeft", META),
        "Command with an arrow moves the caret to the row's end in the field focused"
    );
    assert!(
        !prevented(&host, "j", "KeyJ", CTRL),
        "a chord nobody answers"
    );

    window.set_consumed_keys(SurfaceConsumedKeys::default());
    assert!(!prevented(&host, "ArrowLeft", "ArrowLeft", META));
}
