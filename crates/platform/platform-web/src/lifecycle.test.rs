//! What a page's app hears of its page going and of the network, against a real browser.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;

use platform_core::{AppAttention, Connection, Event, EventHandler, Platform, WindowConfig};
use telar_platform_web::{WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

#[derive(Clone, Debug, PartialEq)]
enum Heard {
    Attention(AppAttention),
    Connection(Connection),
    Resumed,
    Leaving,
}

struct Recorder(Rc<RefCell<Vec<Heard>>>);

impl EventHandler<WebWindow> for Recorder {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        self.0.borrow_mut().push(Heard::Resumed);
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        let heard = match event {
            Event::AppAttentionChanged { attention } => Heard::Attention(attention),
            Event::ConnectionChanged { connection } => Heard::Connection(connection),
            _ => return,
        };
        self.0.borrow_mut().push(heard);
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}

    fn on_leaving(&mut self) {
        self.0.borrow_mut().push(Heard::Leaving);
    }
}

fn dispatch(target: &web_sys::EventTarget, name: &str) {
    let event = web_sys::Event::new(name).unwrap();
    target.dispatch_event(&event).unwrap();
}

#[wasm_bindgen_test]
fn a_page_that_goes_tells_its_app_at_once_with_what_was_still_to_be_heard() {
    let window = web_sys::window().unwrap();
    let document = window.document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let config = WebPlatformConfig {
        autofocus: false,
        ..WebPlatformConfig::default()
    };
    WebPlatform::with_host(host, config)
        .run(WindowConfig::default(), Recorder(heard.clone()))
        .expect("the platform mounted");
    let attention = match document.hidden() {
        true => AppAttention::Hidden,
        false => AppAttention::Focused,
    };
    assert_eq!(
        heard.take(),
        [
            Heard::Attention(attention),
            Heard::Connection(Connection::Online),
            Heard::Resumed
        ],
        "told before it resumes"
    );

    dispatch(&window, "offline");
    dispatch(&window, "pagehide");
    assert_eq!(
        heard.take(),
        [Heard::Connection(Connection::Offline), Heard::Leaving],
        "no frame ran in between"
    );

    dispatch(&window, "online");
    dispatch(&window, "pageshow");
    dispatch(&window, "pagehide");
    assert_eq!(
        heard.take(),
        [
            Heard::Connection(Connection::Online),
            Heard::Attention(attention),
            Heard::Leaving
        ],
        "a page kept and shown again hears of it, and is told again as it goes"
    );
}
