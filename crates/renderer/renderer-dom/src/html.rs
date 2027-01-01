//! A frame written out as markup, for a page that has to show the app before its module has run.
//!
//! The same [`Frame`] the reconcile brings the live document in line with, written in the order the reconcile gives an element its attributes: what a browser parses out of this is what the reconcile would have built on a first frame, element for element and attribute for attribute. Nothing here asks a browser anything, so it runs wherever the app can be run without one.

use std::fmt::Write;
use std::rc::Rc;

use geometry_core::Size;
use renderer_core::{Color, DrawCommand, ImageData, TextStyle};

use crate::box_key::BoxKey;
use crate::document::{
    self, ARRIVAL_ID, AUDIT_ATTRIBUTE, BoxNode, Content, DOCUMENT_SCROLL_OVERRIDES, HELD_ATTRIBUTE,
    HOST_ANCHOR, HOST_ATTRIBUTE, ID_ATTRIBUTE, Node, PaintNode, RESET, RESET_ID, SPOKEN_ATTRIBUTE,
    Surface, Words,
};
use crate::inline::{Inline, InlineElement, Said, write_markup};
use crate::markup::attribute;

/// One frame as a page writes it before the app runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prerendered {
    /// The attributes the element the app fills carries, in the order they are written: what marks it as the app's, and the surface's own background.
    pub host_attributes: Vec<(String, String)>,
    /// The element's content.
    pub markup: String,
    /// What this frame needs in `<head>` besides the [`reset_stylesheet`]: the document scroller's arrival margin, so a fragment the browser follows before the app runs already stops short of the bars fixed over the page. Empty when there is none.
    pub head: String,
}

impl Prerendered {
    /// The host's attributes as they are written inside its start tag, each with a leading space.
    pub fn host_attributes_html(&self) -> String {
        let mut out = String::new();
        for (name, value) in &self.host_attributes {
            attribute(&mut out, name, value);
        }
        out
    }
}

/// The stylesheet a document needs in its `<head>` for the boxes inside the host to look as they will once the app is running, as a `<style>` the running app recognizes as its own and does not add again.
pub fn reset_stylesheet() -> String {
    format!("<style id=\"{RESET_ID}\">{RESET}</style>")
}

/// Writes the document `commands` describe, laid out at `size`, as a browser would first show it: the page at its top, with nothing asked of it yet.
///
/// A bitmap drawn inside a drawing is written with its address when it is linked from one, and without its pixels when the app made them, which only the running app can encode: the client that takes the page over fills in just the address. A masked line of text sits on a baseline estimated from its size rather than measured.
pub fn prerender(size: Size, commands: &[DrawCommand], clear: Option<Color>) -> Prerendered {
    let mut surface = PageAtRest {
        size,
        scrolling: false,
    };
    let frame = document::describe_frame(commands, clear, &mut surface, false);
    let mut style = String::from("position:relative;");
    crate::paint::declare(&mut style, "anchor-name", HOST_ANCHOR);
    if let Some(color) = frame.background {
        crate::paint::declare(&mut style, "background-color", &crate::paint::color(color));
        crate::paint::declare(&mut style, "color-scheme", crate::paint::scheme_of(color));
    }
    if frame.isolate_host {
        crate::paint::declare(&mut style, "isolation", "isolate");
    }
    let mut host_attributes = vec![(HOST_ATTRIBUTE.to_string(), String::new())];
    if frame.primary.is_some() {
        for (name, value) in DOCUMENT_SCROLL_OVERRIDES {
            crate::paint::declare(&mut style, name, value);
        }
        host_attributes.push((
            platform_core::primary_scroll::DOCUMENT_SCROLL_ATTRIBUTE.to_string(),
            String::new(),
        ));
    }
    host_attributes.push(("style".to_string(), style));
    let head = frame
        .primary
        .and_then(|_| document::arrival_rule(frame.arrival_margin))
        .map(|rule| format!("<style id=\"{ARRIVAL_ID}\">{rule}</style>"))
        .unwrap_or_default();
    let mut markup = String::new();
    for node in &frame.children {
        match node {
            Node::Box(node) => write_box(&mut markup, node),
            Node::Paint(node) => write_paint(&mut markup, node, None, false),
            Node::Words(_) | Node::Held(_) => {}
        }
    }
    Prerendered {
        host_attributes,
        markup,
        head,
    }
}

/// A page that has not scrolled and whose host stands at its origin, which is what a browser shows before anything has moved it.
struct PageAtRest {
    size: Size,
    scrolling: bool,
}

impl Surface for PageAtRest {
    fn size(&mut self) -> Option<Size> {
        Some(self.size)
    }

    fn hold_document_scroll(&mut self, _id: renderer_core::ElementId) {
        self.scrolling = true;
    }

    fn fixed_origin(&mut self) -> Option<(f32, f32)> {
        self.scrolling.then_some((0.0, 0.0))
    }

    fn host_origin(&mut self) -> (f32, f32) {
        (0.0, 0.0)
    }

    /// The page was laid out with the host filling it.
    fn viewport(&mut self) -> Option<Size> {
        Some(self.size)
    }

    fn image_href(&mut self, data: &ImageData) -> Option<Rc<str>> {
        data.linked_source()
            .map(|linked| platform_core::asset_url(linked.url()).into())
    }

    /// Half the leading the line box adds, then an ascent of four fifths of the size, which is what most faces come to.
    fn baseline(&mut self, style: &TextStyle) -> f32 {
        let size = style.font_size;
        let line = match style.line_height {
            renderer_core::LineHeight::Times(factor) => size * factor,
            renderer_core::LineHeight::Natural => size * 1.2,
        };
        (line - size) / 2.0 + size * 0.8
    }

    /// The browser's default, which the page is laid out at: a reader who set another sees its text scaled by the browser before the app runs.
    fn root_font_size(&mut self) -> f32 {
        crate::document::DEFAULT_ROOT_FONT_SIZE
    }

    /// Nothing measures a page written ahead of time, so its readings are set at their own size until the browser takes the page over.
    fn text_width(&mut self, _text: &str, _style: &TextStyle) -> f32 {
        0.0
    }
}

fn write_box(out: &mut String, node: &BoxNode) {
    let _ = write!(out, "<{}", node.tag);
    attribute(out, ID_ATTRIBUTE, &node.key.to_string());
    for (name, value) in node.described.attributes(node.key) {
        if let Some(value) = value {
            attribute(out, name, &value);
        }
    }
    if let Some((picture, width)) = &node.picture {
        for (name, value) in document::picture_attributes(picture, *width) {
            if let Some(value) = value {
                attribute(out, name, &value);
            }
        }
    }
    if let Some(rect) = node.audit {
        let rect = format!("{} {} {} {}", rect.x, rect.y, rect.width, rect.height);
        attribute(out, AUDIT_ATTRIBUTE, &rect);
    }
    if !node.style.is_empty() {
        attribute(out, "style", &node.style);
    }
    out.push('>');
    if node.tag == "img" {
        return;
    }
    match &node.content {
        Content::Children { children, pieces } => {
            if let Some(name) = &node.spoken {
                let spoken = InlineElement::new("span").with(SPOKEN_ATTRIBUTE, "");
                write_markup(out, &[Inline::Element(spoken.saying(name))]);
            }
            for child in children {
                match child {
                    Node::Box(child) => write_box(out, child),
                    Node::Paint(paint) => write_paint(out, paint, None, true),
                    Node::Words(words) => write_words(out, words, node.key),
                    Node::Held(held) => {
                        out.push_str("<span");
                        attribute(out, HELD_ATTRIBUTE, held.beside.attribute());
                        out.push('>');
                        write_box(out, &held.node);
                        out.push_str("</span>");
                    }
                }
            }
            for piece in pieces {
                write_paint(out, piece, Some(node.key), true);
            }
        }
        Content::Text { text, runs, muted } => {
            let said = Said {
                spoken: node.spoken.as_deref(),
                text,
                runs: runs.as_deref(),
                muted: *muted,
            };
            write_markup(out, &said.inlines(node.key));
        }
        Content::Drawing(markup) => out.push_str(markup),
    }
    let _ = write!(out, "</{}>", node.tag);
}

/// Paint that is not a box. Inside a box it is out of the accessibility tree, where a role with a content model would count it as a child; at the host's own level it is a panel the boxes stand on.
fn write_paint(out: &mut String, node: &PaintNode, owner: Option<BoxKey>, presentation: bool) {
    out.push_str("<div");
    if presentation {
        attribute(out, "role", "presentation");
    }
    if !node.style.is_empty() {
        attribute(out, "style", &node.style);
    }
    if node.muted {
        attribute(out, "aria-hidden", "true");
    }
    out.push('>');
    let said = Said::plain(&node.text, owner.and(node.runs.as_deref()));
    write_markup(out, &said.inlines(owner.unwrap_or_default()));
    out.push_str("</div>");
}

/// The words of a paragraph between two of the boxes set among them, inline where they stand.
fn write_words(out: &mut String, words: &Words, owner: BoxKey) {
    out.push_str("<span");
    if words.muted {
        attribute(out, "aria-hidden", "true");
    }
    out.push('>');
    write_markup(out, &crate::runs::inlines(&words.runs, owner));
    out.push_str("</span>");
}

#[cfg(test)]
#[path = "html.test.rs"]
mod tests;

#[cfg(test)]
#[path = "html.forced_colors.test.rs"]
mod forced_colors_tests;
