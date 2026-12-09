//! The page's time, which the runner moves the app's clock to, and the time an event is stamped with, against a real browser.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::time::Duration;

use platform_core::{Event, EventHandler, Platform, Window, WindowConfig};
use telar_platform_web::{WebPlatform, WebPlatformConfig, WebWindow};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web_time::Instant;

wasm_bindgen_test_configure!(run_in_browser);

thread_local! {
    static WINDOW: RefCell<Option<WebWindow>> = const { RefCell::new(None) };
    static HOST: RefCell<Option<web_sys::HtmlElement>> = const { RefCell::new(None) };
    static MOVES: RefCell<Vec<(Instant, Instant)>> = const { RefCell::new(Vec::new()) };
}

/// Keeps the window, and when each pointer move happened beside when it was handled.
struct Keeping;

impl EventHandler<WebWindow> for Keeping {
    fn on_resume(&mut self, window: &WebWindow) -> bool {
        WINDOW.with(|kept| *kept.borrow_mut() = Some(window.clone()));
        true
    }

    fn on_event(&mut self, event: Event, at: Instant, window: &WebWindow) {
        if matches!(event, Event::PointerMoved { .. }) {
            MOVES.with(|moves| moves.borrow_mut().push((at, window.now())));
        }
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}

    fn about_to_wait(&mut self) -> Option<Instant> {
        None
    }
}

/// The page's one app, mounted by whichever test asks first.
fn mounted() -> (WebWindow, web_sys::HtmlElement) {
    if let Some(host) = HOST.with(|kept| kept.borrow().clone()) {
        return (window(), host);
    }
    let document = web_sys::window().unwrap().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let config = WebPlatformConfig {
        autofocus: false,
        ..WebPlatformConfig::default()
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Keeping)
        .expect("the platform mounted");
    HOST.with(|kept| *kept.borrow_mut() = Some(host.clone()));
    (window(), host)
}

fn window() -> WebWindow {
    WINDOW.with(|kept| kept.borrow().clone()).expect("resumed")
}

async fn page_waits(wait: Duration) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                &resolve,
                i32::try_from(wait.as_millis()).unwrap(),
            )
            .unwrap();
    });
    wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
}

/// A pointer move whose `timeStamp` reads `stamp`, as one the browser took that long after the page's time origin.
fn move_stamped(stamp: f64) -> web_sys::PointerEvent {
    let event = web_sys::PointerEvent::new("pointermove").unwrap();
    let held = js_sys::Object::new();
    js_sys::Reflect::set(&held, &"value".into(), &JsValue::from_f64(stamp)).unwrap();
    js_sys::Object::define_property(&event, &"timeStamp".into(), &held);
    event
}

#[wasm_bindgen_test]
async fn the_window_reads_the_time_passing_on_the_page() {
    let (window, _) = mounted();

    let wait = Duration::from_millis(30);
    let before = window.now();
    page_waits(wait).await;
    assert!(
        window.now() > before,
        "the page's own timer ran, so its time moved"
    );
}

#[wasm_bindgen_test]
async fn moves_handled_together_keep_the_time_their_stamps_put_between_them() {
    let (_, host) = mounted();
    let page = web_sys::window().unwrap().performance().unwrap().now();

    for stamp in [page - 50.0, page - 10.0] {
        host.dispatch_event(&move_stamped(stamp)).unwrap();
    }
    page_waits(Duration::from_millis(50)).await;

    let moves = MOVES.with(|moves| moves.borrow().clone());
    let [(first, first_handled), (second, second_handled)] = moves[..] else {
        panic!("both moves reach the app: {moves:?}");
    };
    let between = second.duration_since(first);
    assert!(
        between.abs_diff(Duration::from_millis(40)) < Duration::from_micros(1),
        "40 ms apart as the browser stamped them: {between:?}"
    );
    assert!(
        second < first_handled,
        "the first was handled only after the second happened, and is still timed when it happened"
    );
    assert!(first < second && second <= second_handled);
}
