//! Which keys a document surface keeps from the page for the app's shortcuts, against a real browser: what the app said its shortcut tables answer, on top of what the focused element declares.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use platform_core::{
    ChordModifiers, ConsumedKeys, Delivery, Event, EventHandler, ModifiersState, Platform,
    SurfaceConsumedKeys, Window, WindowConfig,
};
use telar_platform_web::{PageNames, WebPlatform, WebPlatformConfig, WebWindow};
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

const NONE: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};
const ALT: ModifiersState = ModifiersState {
    is_alt: true,
    ..NONE
};
const CTRL: ModifiersState = ModifiersState {
    is_ctrl: true,
    ..NONE
};

/// Presses the key the layout reads as `key` on the physical key `code` with `held` held, on `target`, and reports whether its default action was prevented.
fn prevented(target: &web_sys::Element, key: &str, code: &str, held: ModifiersState) -> bool {
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(key);
    init.set_code(code);
    init.set_shift_key(held.is_shift);
    init.set_ctrl_key(held.is_ctrl);
    init.set_alt_key(held.is_alt);
    init.set_meta_key(held.is_meta);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event =
        web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();
    target.dispatch_event(&event).unwrap();
    let up = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keyup", &init).unwrap();
    target.dispatch_event(&up).unwrap();
    event.default_prevented()
}

fn element(
    document: &web_sys::Document,
    host: &web_sys::HtmlElement,
    keys: &str,
) -> web_sys::Element {
    let element = document.create_element("div").unwrap();
    element.set_attribute("tabindex", "0").unwrap();
    element
        .set_attribute(platform_core::consumed_keys::CONSUMED_KEYS_ATTRIBUTE, keys)
        .unwrap();
    host.append_child(&element).unwrap();
    element
}

#[wasm_bindgen_test]
fn a_chord_the_app_s_shortcuts_answer_is_kept_wherever_focus_is_and_the_focused_box_keeps_its_own()
{
    let document = web_sys::window().unwrap().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let button = element(&document, &host, &ConsumedKeys::ACTIVATION.to_names());
    let slider = element(
        &document,
        &host,
        &(ConsumedKeys::HORIZONTAL_ARROWS
            | ConsumedKeys::HORIZONTAL_ARROWS.chord(ChordModifiers::ALT))
        .to_names(),
    );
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
        .run(WindowConfig::default(), Idle)
        .expect("the platform mounted");
    let window = WINDOW.with(|kept| kept.borrow().clone()).expect("resumed");
    let host: web_sys::Element = host.into();

    assert!(
        !prevented(&button, "ArrowLeft", "ArrowLeft", ALT),
        "before the app says it answers Alt+←, it goes back through the history"
    );
    window.set_consumed_keys(SurfaceConsumedKeys {
        commands: ConsumedKeys::ARROW_LEFT.chord(ChordModifiers::ALT)
            | ConsumedKeys::character('k').chord(ChordModifiers::CTRL)
            | ConsumedKeys::character('1').chord(ChordModifiers::ALT)
            | ConsumedKeys::character('/'),
        focused: ConsumedKeys::character('j').chord(ChordModifiers::CTRL),
    });

    assert!(
        prevented(&button, "ArrowLeft", "ArrowLeft", ALT),
        "a chord the app answers"
    );
    assert!(prevented(&button, "k", "KeyK", CTRL));
    assert!(prevented(&button, "1", "Digit1", ALT));
    assert!(
        prevented(&button, "¡", "Digit1", ALT),
        "a chord the layout composed into another character is read by its physical key"
    );
    assert!(
        !prevented(&button, "ArrowRight", "ArrowRight", ALT),
        "a chord nobody answers"
    );
    assert!(
        !prevented(&button, "j", "KeyJ", CTRL),
        "on a document the element focused says what it keeps, not the report"
    );
    assert!(!prevented(&button, "2", "Digit2", ALT));
    assert!(
        prevented(&button, "Enter", "Enter", NONE),
        "the focused box keeps its own keys"
    );
    assert!(!prevented(&button, "ArrowDown", "ArrowDown", NONE));

    assert!(
        prevented(&slider, "ArrowRight", "ArrowRight", ALT),
        "a chord the focused box keeps is kept whatever the app's shortcuts answer"
    );
    assert!(
        prevented(&host, "ArrowLeft", "ArrowLeft", ALT),
        "with no box focused"
    );
    assert!(prevented(&host, "/", "Slash", NONE));
    assert!(!prevented(&host, "ArrowRight", "ArrowRight", ALT));

    window.set_consumed_keys(SurfaceConsumedKeys::default());
    assert!(
        !prevented(&button, "ArrowLeft", "ArrowLeft", ALT),
        "once no shortcut answers it, Alt+← is the page's again"
    );
}
