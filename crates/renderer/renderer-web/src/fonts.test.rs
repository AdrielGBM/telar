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
