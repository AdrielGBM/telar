use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use super::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn a_served_page_stays_with_what_fits_it_until_a_frame_stands_in_its_place() {
    let document = dom_window().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    host.set_inner_html("<main>Hola</main>");
    document.body().unwrap().append_child(&host).unwrap();
    let rules = document.create_element("style").unwrap();
    rules.set_id("telar-readers");
    document.body().unwrap().append_child(&rules).unwrap();

    let canvas = canvas_in(&host).unwrap();
    assert_eq!(host.text_content().as_deref(), Some("Hola"));
    assert!(rules.is_connected());

    canvas.release_served();
    assert_eq!(host.text_content().as_deref(), Some(""));
    assert!(!rules.is_connected());
    host.remove();
}
