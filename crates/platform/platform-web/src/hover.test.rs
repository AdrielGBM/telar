//! The browser's `hover` media feature as a `PointerHover`, against a real page. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use platform_core::PointerHover;
use telar_platform_web::{hover_of, read_pointer_hover};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn the_reading_agrees_with_the_hover_query() {
    let hovers = web_sys::window()
        .unwrap()
        .match_media("(hover: hover)")
        .unwrap()
        .unwrap()
        .matches();
    assert_eq!(read_pointer_hover() == PointerHover::Available, hovers);
}

#[wasm_bindgen_test]
fn only_a_pointer_the_browser_says_cannot_hover_is_unavailable() {
    assert_eq!(hover_of(Some(false)), PointerHover::Unavailable);
    assert_eq!(hover_of(Some(true)), PointerHover::Available);
    assert_eq!(hover_of(None), PointerHover::Available);
}
