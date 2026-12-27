use std::sync::Arc;

use renderer_core::{Color, FontFamily, RendererFactory, TextMetrics, TextStyle};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use super::*;

wasm_bindgen_test_configure!(run_in_browser);

const ATTRIBUTES: FaceAttributes = FaceAttributes {
    family: "data-family",
    weight: "data-weight",
    style: "data-style",
};

fn face_of(attributes: &[(&str, &str)]) -> FontAsset {
    let link: web_sys::HtmlLinkElement = crate::dom_window()
        .document()
        .unwrap()
        .create_element("link")
        .unwrap()
        .dyn_into()
        .unwrap();
    for (name, value) in attributes {
        link.set_attribute(name, value).unwrap();
    }
    PageFace::of(&link, &ATTRIBUTES).over(b"face".to_vec())
}

#[wasm_bindgen_test]
fn a_preloaded_face_is_declared_as_its_rule_declares_it() {
    assert_eq!(
        face_of(&[
            ("data-family", "Display"),
            ("data-weight", "300 700"),
            ("data-style", "italic"),
        ]),
        FontAsset::bytes(b"face".to_vec())
            .named("Display")
            .with_weight(FontWeight::range(300, 700).unwrap())
            .with_style(FontStyle::Italic)
    );
}

#[wasm_bindgen_test]
fn a_preloaded_face_that_says_only_its_family_keeps_the_weights_of_its_file() {
    assert_eq!(
        face_of(&[("data-family", "Display")]),
        FontAsset::bytes(b"face".to_vec()).named("Display")
    );
}

const TEST_FACE: &[u8] = include_bytes!("../../renderer-text/test-fonts/TelarTest.ttf");

/// Preloads the face at `href` in the page, as a packaged page does for each face the app declares.
fn preload(family: &str, href: &str) -> web_sys::HtmlLinkElement {
    let document = crate::dom_window().document().unwrap();
    let link: web_sys::HtmlLinkElement =
        document.create_element("link").unwrap().dyn_into().unwrap();
    link.set_rel("preload");
    link.set_attribute("as", "font").unwrap();
    link.set_attribute(ATTRIBUTES.family, family).unwrap();
    link.set_href(href);
    document.head().unwrap().append_child(&link).unwrap();
    link
}

fn width_in(metrics: &dyn TextMetrics, family: &str, weight: u16) -> f32 {
    let style = TextStyle::new(16.0, Color::BLACK)
        .with_font_family(FontFamily::named(family))
        .with_font_weight(weight);
    metrics
        .measure("Programación", None, f32::INFINITY, &style)
        .0
}

fn canvas_metrics() -> Arc<dyn TextMetrics> {
    let canvas = crate::dom_window()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    RendererFactory::<()>::text_metrics(&crate::WebGpuRendererFactory::new(
        crate::CanvasSurface::wrap(canvas),
    ))
}

#[wasm_bindgen_test]
async fn a_canvas_lays_text_out_before_any_face_of_its_page_arrives_and_again_once_one_does() {
    let metrics = canvas_metrics();
    let missing = preload("Never Arrives", "/no-such-face.ttf");
    let bytes = js_sys::Array::of1(&js_sys::Uint8Array::from(TEST_FACE));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&bytes).unwrap();
    let arriving = preload(
        "Arrives",
        &web_sys::Url::create_object_url_with_blob(&blob).unwrap(),
    );
    load_page_fonts(&ATTRIBUTES);

    let waiting = width_in(&*metrics, "Arrives", 400);
    assert!(waiting > 0.0, "text has room while its face is fetched");
    assert!(width_in(&*metrics, "Arrives", 700) > 0.0, "at any weight");
    let generation = metrics.generation();
    for _ in 0..200 {
        if metrics.generation() != generation {
            break;
        }
        let tick = js_sys::Promise::new(&mut |resolve, _| {
            let _ = crate::dom_window()
                .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 10);
        });
        let _ = JsFuture::from(tick).await;
    }
    assert_ne!(
        width_in(&*metrics, "Arrives", 400),
        waiting,
        "the face that arrived sets its family's text"
    );
    assert_eq!(
        width_in(&*metrics, "Never Arrives", 400),
        waiting,
        "a face that never arrives leaves its text where it was"
    );
    missing.remove();
    arriving.remove();
}
