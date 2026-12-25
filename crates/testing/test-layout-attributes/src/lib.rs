//! Every layout attribute of the markup on every tag that takes it, compiled as an application compiles it, for the tests to draw with it and without it.

#![warn(missing_docs)]

use std::sync::Arc;

use telar::{
    Color, ImageData, LayoutError, LayoutItem, Rect, RectStyle, RenderNode, RwSignal, SvgData,
    signal,
};

/// A small application's worth of boxes, as it is written and as it is built.
pub struct Drawn {
    /// The markup.
    pub source: &'static str,
    /// Builds what the markup says.
    pub build: fn() -> Result<Box<dyn LayoutItem>, LayoutError>,
}

/// One layout attribute on one tag that takes it.
pub struct Attribute {
    /// The tag.
    pub tag: &'static str,
    /// The attribute.
    pub key: &'static str,
    /// What the attribute is written into.
    pub without: Drawn,
    /// The same with the attribute, once for each value tried.
    pub with: &'static [Drawn],
}

#[allow(missing_docs)]
mod written {
    use super::*;

    include!(concat!(env!("OUT_DIR"), "/attributes.rs"));
}

pub use written::ATTRIBUTES;

fn typed() -> RwSignal<String> {
    signal("Two words".to_string())
}

fn picture() -> ImageData {
    ImageData::new([208, 32, 32, 255].repeat(400), 20, 20).expect("a whole picture")
}

fn drawing() -> Arc<SvgData> {
    let source = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" width="20" height="20"><path d="M-9 0h38v20H-9z" fill="#d02020"/></svg>"##;
    Arc::new(SvgData::from_str(source).expect("a whole drawing"))
}

fn disc(rect: Rect) -> RenderNode {
    RenderNode::rect(
        Rect::new(0.0, 0.0, rect.width + 6.0, rect.height),
        RectStyle::filled(Color::from_rgb_u8(208, 32, 32), 0.0),
    )
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
