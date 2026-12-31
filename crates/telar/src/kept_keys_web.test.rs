//! The keys a person gave an app's commands, kept in a browser and brought back on a page that was prerendered: the first tree is built from the keys the page was written with, and theirs follow. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(all(target_arch = "wasm32", feature = "web-dom"))]

use std::cell::RefCell;

use telar::backend::{frontend_paths, install_application};
use telar::{
    App, AppConfig, AppId, AppIdentity, Container, LayoutItem, LayoutStyle, keep_rebound_keys,
    peek_rebound_keys,
};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const NAME: &str = "kept-keys-probe";
const KEYS: &str = "probe.keys";
const KEPT: &str = "edit.save\tMod+Alt+S\n";
const PAGE: &str = r#"<div id="telar-root"></div><script type="application/json" id="telar-state">
{"version":2,"location":null,"locale":null,"preferences":{},"surface":{"width":320,"height":240},"signals":{}}
</script>"#;

thread_local! {
    static BUILT_WITH: RefCell<Option<String>> = const { RefCell::new(None) };
}

struct Root;

impl App for Root {
    fn root(&self) -> Box<dyn LayoutItem> {
        BUILT_WITH.set(Some(peek_rebound_keys().to_string()));
        Box::new(Container::new(LayoutStyle::new(), vec![]).expect("a box builds"))
    }
}

fn window() -> web_sys::Window {
    web_sys::window().expect("a window")
}

async fn settle() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 100);
    });
    let _ = JsFuture::from(promise).await;
}

#[wasm_bindgen_test]
async fn a_prerendered_page_is_taken_over_before_the_keys_kept_there_are_in_force() {
    let storage = window().local_storage().expect("a page has storage");
    let storage = storage.expect("a page has storage");
    let key = format!("{NAME}:{KEYS}");
    storage.set_item(&key, KEPT).expect("the keys are kept");
    let body = window().document().and_then(|document| document.body());
    let body = body.expect("a body");
    body.insert_adjacent_html("beforeend", PAGE)
        .expect("the page's state is in place");

    let identity = AppIdentity::new(NAME, AppId::for_package(NAME));
    install_application(&identity, frontend_paths());
    keep_rebound_keys(KEYS);
    telar::run_app(AppConfig::default(), Root, identity);
    settle().await;

    assert_eq!(BUILT_WITH.take().as_deref(), Some(""));
    assert_eq!(peek_rebound_keys().to_string(), KEPT);
    let kept = storage.get_item(&key).expect("the storage is read");
    assert_eq!(kept.as_deref(), Some(KEPT));
}
