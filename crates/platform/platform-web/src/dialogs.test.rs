use services_core::FileDialog;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use super::accept_of;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn a_request_without_filters_accepts_every_file() {
    assert_eq!(accept_of(&FileDialog::new()), "");
}

#[wasm_bindgen_test]
fn every_extension_of_every_filter_is_listed_with_a_dot() {
    let request = FileDialog::new()
        .filter("Images", &["png", "jpg"])
        .filter("Text", &["txt"]);
    assert_eq!(accept_of(&request), ".png,.jpg,.txt");
}
