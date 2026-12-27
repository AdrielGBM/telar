//! The faces a page ships, fetched into the shaper a canvas draws with.

use renderer_core::{FontAsset, FontStyle, FontWeight};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

/// The attributes a font preload carries, each saying what one descriptor of the face's `@font-face` does.
pub struct FaceAttributes {
    /// Names the family. A preload without it is not one of the app's.
    pub family: &'static str,
    /// Says the weights the face covers; without it they are the ones its file has.
    pub weight: &'static str,
    /// Says the slant the face is drawn with; without it the face is upright.
    pub style: &'static str,
}

/// Fetches every face the page preloads for this app, each preload declaring its face in `attributes`, and adds each to the shaper's database as it lands.
///
/// A canvas cannot use an `@font-face`: its glyphs are shaped from bytes, and the browser never hands a loaded face's bytes to the page. So the faces are fetched again — from the cache the preload already filled, since both are anonymous CORS requests for the same URL. Nothing waits for them: the app starts drawing in the faces it has, the shaper's own when it has no other, and each one that lands re-measures and redraws once.
pub fn load_page_fonts(attributes: &FaceAttributes) {
    let Some(document) = crate::dom_window().document() else {
        return;
    };
    let Ok(links) = document.query_selector_all(&format!(
        "link[rel~=preload][as=font][{}]",
        attributes.family
    )) else {
        return;
    };
    for index in 0..links.length() {
        let Some(link) = links
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::HtmlLinkElement>().ok())
        else {
            continue;
        };
        let declaration = PageFace::of(&link, attributes);
        let href = link.href();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch_bytes(&href).await {
                Ok(bytes) if is_sfnt(&bytes) => {
                    renderer_text::fonts::add_faces(vec![declaration.over(bytes)]);
                    if let Some(wake) = platform_core::loop_waker() {
                        wake();
                    }
                }
                Ok(_) => tracing::warn!(
                    "{href} is a WOFF file, which only a document can use; a canvas needs the face as TTF or OTF"
                ),
                Err(e) => tracing::warn!("could not fetch the font {href}: {e:?}"),
            }
        });
    }
}

/// What a preload declares of the face it brings.
struct PageFace {
    family: String,
    weight: Option<FontWeight>,
    style: FontStyle,
}

impl PageFace {
    fn of(link: &web_sys::HtmlLinkElement, attributes: &FaceAttributes) -> Self {
        Self {
            family: link.get_attribute(attributes.family).unwrap_or_default(),
            weight: link
                .get_attribute(attributes.weight)
                .and_then(|css| FontWeight::from_css(&css)),
            style: link
                .get_attribute(attributes.style)
                .and_then(|name| FontStyle::from_css_name(&name))
                .unwrap_or_default(),
        }
    }

    fn over(self, bytes: Vec<u8>) -> FontAsset {
        let mut face = FontAsset::bytes(bytes).with_style(self.style);
        if !self.family.is_empty() {
            face = face.named(self.family);
        }
        match self.weight {
            Some(weight) => face.with_weight(weight),
            None => face,
        }
    }
}

async fn fetch_bytes(url: &str) -> Result<Vec<u8>, JsValue> {
    let response: web_sys::Response = JsFuture::from(crate::dom_window().fetch_with_str(url))
        .await?
        .dyn_into()?;
    if !response.ok() {
        return Err(JsValue::from_str(&format!("HTTP {}", response.status())));
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// Whether the bytes are a TrueType or OpenType face, which a shaper reads, rather than a WOFF wrapper, which only a browser unpacks.
fn is_sfnt(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf")
    )
}

#[cfg(test)]
#[path = "fonts.test.rs"]
mod tests;
