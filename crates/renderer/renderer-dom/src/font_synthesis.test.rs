//! A face is drawn at the weights it is declared to cover, as on every other target: a bold asked of one that has none is not thickened by the browser. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{
    Color, DrawCommand, Element, ElementId, FontFamily, RenderBackend, Semantics, TextMetrics,
    TextStyle,
};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const FACE: &[u8] = include_bytes!("../../renderer-text/test-fonts/TelarTest.ttf");
const FAMILY: &str = "Telar One Weight";
const WHOLE_FAMILY: &str = "Telar Every Weight";
const TEXT: &str = "Wide Words";
const SIZE: f32 = 80.0;

fn document() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}

/// Adds the face to the page as `family`, declared to cover `weights`.
async fn load_face(family: &str, weights: &str) {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(FACE));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
    let url = web_sys::Url::create_object_url_with_blob(&blob).expect("a blob url");
    let declared = web_sys::FontFaceDescriptors::new();
    declared.set_weight(weights);
    let face =
        web_sys::FontFace::new_with_str_and_descriptors(family, &format!("url({url})"), &declared)
            .expect("a face");
    document().fonts().add(&face).expect("added to the page");
    JsFuture::from(face.load().expect("a load"))
        .await
        .expect("the face loads");
}

fn style(family: &str, weight: u16) -> TextStyle {
    TextStyle::new(SIZE, Color::BLACK)
        .with_font_family(FontFamily::Named(family.into()))
        .with_font_weight(weight)
}

/// A page showing [`TEXT`] in bold, and the element that holds it.
fn page() -> (web_sys::HtmlElement, web_sys::Element) {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .unwrap()
        .dyn_into()
        .unwrap();
    document().body().unwrap().append_child(&host).unwrap();
    let rect = Rect::new(0.0, 0.0, 800.0, 120.0);
    DomRenderer::new(host.clone())
        .expect("a renderer on the host")
        .render_frame(
            &[
                DrawCommand::PushElement {
                    element: Arc::new(Element::new(ElementId(1), Semantics::group(), "", rect)),
                },
                DrawCommand::Text {
                    text: Arc::from(TEXT),
                    spans: None,
                    rect,
                    style: Arc::new(style(FAMILY, 700)),
                },
                DrawCommand::PopElement,
            ],
            None,
        )
        .expect("the frame reconciled");
    let all = host.query_selector_all("*").unwrap();
    let text = (0..all.length())
        .filter_map(|i| all.item(i)?.dyn_into::<web_sys::Element>().ok())
        .find(|element| {
            element.child_element_count() == 0 && element.text_content().as_deref() == Some(TEXT)
        })
        .expect("the paragraph is in the page");
    (host, text)
}

/// How wide the page lays [`TEXT`] out inside `around` in `family` at `weight`.
fn drawn_width(around: &web_sys::Element, family: &str, weight: u16) -> f32 {
    let span: web_sys::HtmlElement = document()
        .create_element("span")
        .unwrap()
        .dyn_into()
        .unwrap();
    span.set_attribute(
        "style",
        &format!("position:absolute;white-space:pre;font:{weight} {SIZE}px \"{family}\""),
    )
    .unwrap();
    span.set_text_content(Some(TEXT));
    around.append_child(&span).unwrap();
    let width = span.get_bounding_client_rect().width() as f32;
    span.remove();
    width
}

#[wasm_bindgen_test]
async fn a_bold_the_face_lacks_is_neither_made_up_nor_measured_as_if_it_were() {
    load_face(FAMILY, "400").await;
    let (host, text) = page();
    let computed = |property| {
        web_sys::window()
            .unwrap()
            .get_computed_style(&text)
            .unwrap()
            .unwrap()
            .get_property_value(property)
            .unwrap()
    };
    assert_eq!(computed("font-weight"), "700");
    assert_eq!(computed("font-synthesis-weight"), "none");
    assert_eq!(
        computed("font-synthesis-style"),
        "auto",
        "a slant the face lacks is made up on every target"
    );

    let regular = drawn_width(&host, FAMILY, 400);
    let bold = drawn_width(&host, FAMILY, 700);
    assert!((bold - regular).abs() < 0.1, "{bold} for {regular}");
    let (measured, _) = CanvasTextMetrics.measure(TEXT, None, 10_000.0, &style(FAMILY, 700));
    assert!(
        (measured - bold).abs() < 1.0,
        "Telar measured {measured}, the page drew {bold}"
    );
    host.remove();
}

#[wasm_bindgen_test]
async fn a_face_declared_over_its_weights_is_drawn_and_measured_at_each() {
    load_face(WHOLE_FAMILY, "100 900").await;
    let body = document().body().unwrap();
    let mut last = 0.0;
    for weight in [100, 300, 400, 700, 900] {
        let drawn = drawn_width(&body, WHOLE_FAMILY, weight);
        assert!(drawn > last, "{drawn} at {weight} after {last}");
        last = drawn;
        let (measured, _) =
            CanvasTextMetrics.measure(TEXT, None, 10_000.0, &style(WHOLE_FAMILY, weight));
        assert!(
            (measured - drawn).abs() < 1.0,
            "at {weight} Telar measured {measured}, the page drew {drawn}"
        );
    }
}
