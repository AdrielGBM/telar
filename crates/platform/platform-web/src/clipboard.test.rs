//! What a copy made outside the browser's own copy event hands the browser's clipboard, one of the test's own in place of the person's. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use js_sys::{Array, Function, Object, Reflect};
use services_core::{Clipboard, ClipboardContent, FormattedElement, FormattedText};
use telar_platform_web::WebClipboard;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Puts a clipboard that only notes what it is handed in place of the browser's, and gives what it notes it in.
fn noting_clipboard() -> Array {
    let handed = Array::new();
    let clipboard = Object::new();
    for name in ["write", "writeText"] {
        let note = Function::new_with_args(
            "handed, name, what",
            "handed.push([name, what]); return Promise.resolve();",
        );
        let note = note.bind2(&JsValue::NULL, &handed, &name.into());
        Reflect::set(&clipboard, &name.into(), &note).expect("a method");
    }
    let property: Object = Object::new();
    Reflect::set(&property, &"value".into(), &clipboard).expect("a value");
    Reflect::set(&property, &"configurable".into(), &true.into()).expect("a flag");
    let navigator = web_sys::window().expect("a window").navigator();
    Object::<JsValue>::define_property(navigator.unchecked_ref(), &"clipboard".into(), &property);
    handed
}

async fn read(item: &web_sys::ClipboardItem, kind: &str) -> String {
    let blob = JsFuture::from(item.get_type(kind)).await;
    let blob: web_sys::Blob = blob.expect("the item has it").unchecked_into();
    let text = JsFuture::from(blob.text()).await.expect("readable");
    text.as_string().expect("a string")
}

#[wasm_bindgen_test]
async fn a_copy_hands_both_its_versions_at_once_and_words_alone_as_text() {
    let handed = noting_clipboard();
    let formatted = FormattedText::written(|out| {
        out.within(FormattedElement::Strong, |out| out.say("a < b"));
    });

    WebClipboard.put(&ClipboardContent::from("a < b").with_formatted(formatted));
    WebClipboard.put(&"words alone".into());

    assert_eq!(handed.length(), 2);
    let both: Array = handed.get(0).unchecked_into();
    assert_eq!(both.get(0), "write");
    let items: Array = both.get(1).unchecked_into();
    let item: web_sys::ClipboardItem = items.get(0).unchecked_into();
    assert_eq!(read(&item, "text/plain").await, "a < b");
    assert_eq!(read(&item, "text/html").await, "<strong>a &lt; b</strong>");
    let alone: Array = handed.get(1).unchecked_into();
    assert_eq!(alone.get(0), "writeText");
    assert_eq!(alone.get(1), "words alone");
}
