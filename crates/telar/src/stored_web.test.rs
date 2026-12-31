//! What a person chose, over the storage of a real browser. Needs one, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(all(target_arch = "wasm32", feature = "web-dom"))]

use std::sync::Arc;

use platform_web::WebStorage;
use telar::{PreferenceStore, Stored, set_preference_store};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const FONT_SIZE: Stored<f32> = Stored::new("reader.font_size", 1);
const COLUMNS: Stored<u8> = Stored::new("reader.columns", 2).migrate(|version, text| {
    let columns: Option<u8> = text.parse().ok();
    columns.filter(|_| version.is_none())
});

fn page_storage() -> web_sys::Storage {
    let window = web_sys::window().unwrap();
    window.local_storage().unwrap().unwrap()
}

/// What the page's storage holds under a key that ends in `key`, which begins with whose it is.
fn kept(key: &str) -> Option<String> {
    let storage = page_storage();
    let names = (0..storage.length().unwrap()).filter_map(|at| storage.key(at).unwrap());
    let name = names.into_iter().find(|name| name.ends_with(key))?;
    storage.get_item(&name).unwrap()
}

/// Lets `ms` pass, as the runner has the clock follow the browser's.
async fn pass(ms: i32) {
    let passed = js_sys::Promise::new(&mut |passed, _| {
        let window = web_sys::window().unwrap();
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&passed, ms);
    });
    let _ = JsFuture::from(passed).await;
    telar::backend::start_clock();
    reactive_core::fire_timers();
}

#[wasm_bindgen_test]
async fn a_choice_is_written_to_the_page_s_storage_and_one_that_is_there_is_read() {
    page_storage().clear().unwrap();
    WebStorage::new("stored-test").set("reader.columns", Some("3"));
    set_preference_store(Arc::new(WebStorage::new("stored-test")));
    telar::backend::start_clock();

    assert_eq!(COLUMNS.signal(1).get(), 3, "as an earlier visit left it");
    let size = FONT_SIZE.signal(16.0);
    pass(700).await;
    assert_eq!(kept("reader.font_size"), None, "a default is not written");
    size.set(18.0);
    pass(700).await;
    assert_eq!(
        kept("reader.font_size").as_deref(),
        Some(r#"{"version":1,"value":18.0}"#)
    );
    assert_eq!(
        kept("reader.columns").as_deref(),
        Some(r#"{"version":2,"value":3}"#),
        "in the form it has now"
    );
}
