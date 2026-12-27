//! A document sets each letter in the first family of a `font_family` list that has it, at the weight matched inside that family, and is measured that way: what the shaper of every other target does by hand. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use renderer_core::{Color, FontFamily, TextMetrics, TextStyle};
use telar_renderer_dom::CanvasTextMetrics;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const FACE: &[u8] = include_bytes!("../../renderer-text/test-fonts/TelarTest.ttf");
const SIZE: f32 = 80.0;
/// Has every letter but the capital W.
const FIRST: &str = "Telar First Family";
/// Has every letter, at 900 alone.
const HEAVIEST: &str = "Telar Heaviest";
const EVERY_WEIGHT: &str = "Telar All Weights";

fn document() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}

async fn load_face(family: &str, weights: &str, characters: &str) {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(FACE));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
    let url = web_sys::Url::create_object_url_with_blob(&blob).expect("a blob url");
    let declared = web_sys::FontFaceDescriptors::new();
    declared.set_weight(weights);
    declared.set_unicode_range(characters);
    let face =
        web_sys::FontFace::new_with_str_and_descriptors(family, &format!("url({url})"), &declared)
            .expect("a face");
    document().fonts().add(&face).expect("added to the page");
    JsFuture::from(face.load().expect("a load"))
        .await
        .expect("the face loads");
}

fn style(families: &[&str], weight: u16) -> TextStyle {
    let families = families.iter().map(|&name| FontFamily::named(name));
    TextStyle::new(SIZE, Color::BLACK)
        .with_font_family(FontFamily::stack(families))
        .with_font_weight(weight)
}

fn drawn_width(text: &str, families: &[&str], weight: u16) -> f32 {
    let span: web_sys::HtmlElement = document()
        .create_element("span")
        .unwrap()
        .dyn_into()
        .unwrap();
    let families = families
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(",");
    let declarations = [
        ("position", "absolute"),
        ("white-space", "pre"),
        ("font-synthesis", "style"),
        ("font-size", &format!("{SIZE}px")),
        ("font-weight", &weight.to_string()),
        ("font-family", &families),
    ];
    for (property, value) in declarations {
        span.style().set_property(property, value).unwrap();
    }
    span.set_text_content(Some(text));
    document().body().unwrap().append_child(&span).unwrap();
    let width = span.get_bounding_client_rect().width() as f32;
    span.remove();
    width
}

#[wasm_bindgen_test]
async fn a_letter_the_first_family_lacks_is_drawn_and_measured_in_the_next_that_has_it() {
    load_face(FIRST, "400", "U+20-56, U+58-7E").await;
    load_face(HEAVIEST, "900", "U+20-7E").await;
    load_face(EVERY_WEIGHT, "100 900", "U+20-7E").await;

    for (families, weight, set_in, at) in [
        ([FIRST, HEAVIEST, EVERY_WEIGHT], 400, HEAVIEST, 900),
        ([FIRST, EVERY_WEIGHT, HEAVIEST], 400, EVERY_WEIGHT, 400),
        ([FIRST, EVERY_WEIGHT, HEAVIEST], 700, EVERY_WEIGHT, 700),
    ] {
        let expected = drawn_width("W", &[set_in], at);
        let drawn = drawn_width("W", &families, weight);
        assert!(
            (drawn - expected).abs() < 0.1,
            "{families:?} at {weight}: {drawn} for {expected}"
        );
        let own = drawn_width("n", &[FIRST], 400);
        assert!((drawn_width("n", &families, weight) - own).abs() < 0.1);

        let (measured, _) =
            CanvasTextMetrics.measure("nWn", None, 10_000.0, &style(&families, weight));
        let page = drawn_width("nWn", &families, weight);
        assert!(
            (measured - page).abs() < 1.0,
            "Telar measured {measured}, the page drew {page}"
        );
    }
}
