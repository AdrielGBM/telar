//! What a browser says of a key going down or coming up, against a real one: the press the app hears, a modifier held by itself, and the keys whose release never comes.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use platform_core::{
    Delivery, Event, EventHandler, Key, KeyPosition, KeyPress, ModifiersState, Platform,
    WindowConfig,
};
use telar_platform_web::{PageNames, WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

thread_local! {
    static HEARD: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static HOST: RefCell<Option<web_sys::HtmlElement>> = const { RefCell::new(None) };
}

struct Recorder;

impl EventHandler<WebWindow> for Recorder {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        if matches!(
            event,
            Event::KeyPressed(_) | Event::KeyReleased { .. } | Event::ModifiersChanged { .. }
        ) {
            HEARD.with(|heard| heard.borrow_mut().push(event));
        }
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

/// The host the surface is mounted in, once for the whole page: a page has one platform.
fn host() -> web_sys::HtmlElement {
    HOST.with(|kept| {
        kept.borrow_mut()
            .get_or_insert_with(|| {
                let document = web_sys::window().unwrap().document().unwrap();
                let host: web_sys::HtmlElement =
                    document.create_element("div").unwrap().dyn_into().unwrap();
                document.body().unwrap().append_child(&host).unwrap();
                let config = WebPlatformConfig {
                    host: None,
                    autofocus: false,
                    owns_gestures: true,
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
                host
            })
            .clone()
    })
}

/// Has the browser say it runs on `platform`, which is what the keyboard's convention is read from.
fn on(platform: &str) {
    let navigator = web_sys::window().unwrap().navigator();
    for (name, value) in [
        ("platform", JsValue::from_str(platform)),
        ("userAgentData", JsValue::UNDEFINED),
    ] {
        let property = js_sys::Object::new();
        js_sys::Reflect::set(&property, &"value".into(), &value).unwrap();
        js_sys::Reflect::set(&property, &"configurable".into(), &JsValue::TRUE).unwrap();
        js_sys::Object::define_property(&navigator, &name.into(), &property);
    }
}

const NONE: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

fn reported(key: &str, code: &str, held: ModifiersState) -> web_sys::KeyboardEventInit {
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(key);
    init.set_code(code);
    init.set_shift_key(held.is_shift);
    init.set_ctrl_key(held.is_ctrl);
    init.set_alt_key(held.is_alt);
    init.set_meta_key(held.is_meta);
    init.set_bubbles(true);
    init.set_cancelable(true);
    init
}

fn send(name: &str, init: &web_sys::KeyboardEventInit) {
    let event = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict(name, init).unwrap();
    host().dispatch_event(&event).unwrap();
}

async fn next_frames() {
    for _ in 0..2 {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            let _ = web_sys::window().unwrap().request_animation_frame(&resolve);
        });
        wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
    }
}

/// What the app heard since this was last asked.
async fn heard() -> Vec<Event> {
    next_frames().await;
    HEARD.with(|heard| std::mem::take(&mut *heard.borrow_mut()))
}

/// What the app heard of keys since this was last asked, without the modifiers told before each of them.
async fn heard_keys() -> Vec<Event> {
    let mut events = heard().await;
    events.retain(|event| !matches!(event, Event::ModifiersChanged { .. }));
    events
}

/// The one press the app heard since this was last asked.
async fn heard_press() -> KeyPress {
    let events = heard_keys().await;
    let [Event::KeyPressed(press)] = events.as_slice() else {
        panic!("{events:?}");
    };
    press.clone()
}

#[wasm_bindgen_test]
async fn a_press_says_which_key_it_was_and_whether_the_browser_is_repeating_it() {
    on("Win32");
    let init = reported("л", "KeyK", NONE);
    init.set_repeat(true);
    send("keydown", &init);
    let press = heard_press().await;
    assert_eq!(press.key, Key::Char('л'));
    assert_eq!(press.position, Some(KeyPosition::KeyK));
    assert!(press.is_repeat);
    send("keyup", &init);
    heard().await;
}

#[wasm_bindgen_test]
async fn a_character_typed_with_alt_graph_holds_no_ctrl_and_no_alt_but_on_a_mac_option_is_alt() {
    let held = ModifiersState {
        is_alt: true,
        ..NONE
    };
    for (platform, held, modifiers) in [
        (
            "Win32",
            ModifiersState {
                is_ctrl: true,
                ..held
            },
            NONE,
        ),
        ("MacIntel", held, held),
    ] {
        on(platform);
        let init = reported("@", "KeyL", held);
        init.set_key_code(76);
        init.set_modifier_alt_graph(true);
        send("keydown", &init);
        let press = heard_press().await;
        assert_eq!(press.modifiers, modifiers, "{platform}");
        assert_eq!(press.is_alt_graph, platform == "Win32");
        let letter = (platform == "MacIntel").then_some(Key::Char('l'));
        assert_eq!(press.unmodified, letter, "{platform}");
        send("keyup", &init);
        heard().await;
    }
}

#[wasm_bindgen_test]
async fn a_modifier_held_by_itself_is_told_when_it_goes_down_and_when_it_comes_up() {
    on("Win32");
    let shift = ModifiersState {
        is_shift: true,
        ..NONE
    };
    let down = reported("Shift", "ShiftLeft", shift);
    send("keydown", &down);
    down.set_repeat(true);
    send("keydown", &down);
    send("keyup", &reported("Shift", "ShiftLeft", NONE));
    assert_eq!(
        heard().await,
        [
            Event::ModifiersChanged { modifiers: shift },
            Event::ModifiersChanged { modifiers: NONE },
        ]
    );
}
