//! Boxes that come, go and change places among a paragraph's words while the page is up. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{
    Color, Declared, DrawCommand, Element, ElementId, InlineBox, OBJECT_REPLACEMENT, RenderBackend,
    Semantics, Span, TextStyle,
};
use telar_renderer_dom::{DomRenderer, ID_ATTRIBUTE};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const PARAGRAPH: u64 = 1;

enum Part {
    Words(&'static str),
    Held(u64, &'static str),
    /// A box that stays on the line of the word before it.
    Kept(u64, &'static str),
}

use Part::{Held, Kept, Words};

fn element(id: u64, layout: &str, rect: Rect) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(id),
            Semantics::group(),
            layout,
            rect,
        )),
    }
}

fn text(words: &str, spans: Vec<Span>, rect: Rect) -> DrawCommand {
    DrawCommand::Text {
        text: Arc::from(words),
        spans: (!spans.is_empty()).then(|| Arc::from(spans)),
        rect,
        style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
    }
}

/// One paragraph made of `parts`, each box an element of its own holding the words it shows.
fn commands(parts: &[Part]) -> Vec<DrawCommand> {
    let line = Rect::new(0.0, 0.0, 400.0, 20.0);
    let mut said = String::new();
    let mut spans = Vec::new();
    let mut boxes = Vec::new();
    for part in parts {
        match part {
            Words(words) => said.push_str(words),
            Held(id, words) | Kept(id, words) => {
                let held = InlineBox {
                    kept_with_word: matches!(part, Kept(..)),
                    ..InlineBox::new(30.0, 20.0, 14.0)
                };
                let start = said.len() as u32;
                said.push(OBJECT_REPLACEMENT);
                spans.push(Span::new(start..said.len() as u32, Declared::default()).holding(held));
                let rect = Rect::new(0.0, 0.0, 30.0, 20.0);
                boxes.extend([
                    element(*id, "display:inline-block;width:30px;height:20px;", rect),
                    text(words, Vec::new(), rect),
                    DrawCommand::PopElement,
                ]);
            }
        }
    }
    let mut commands = vec![element(PARAGRAPH, "", line), text(&said, spans, line)];
    commands.extend(boxes);
    commands.push(DrawCommand::PopElement);
    commands
}

struct Page {
    host: web_sys::HtmlElement,
    renderer: DomRenderer,
}

impl Page {
    fn new(parts: &[Part]) -> Self {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .expect("a document");
        let host: web_sys::HtmlElement = document
            .create_element("div")
            .expect("a host element")
            .dyn_into()
            .expect("a div is an HTML element");
        document
            .body()
            .expect("a body")
            .append_child(host.as_ref())
            .expect("the host went into the page");
        let mut page = Self {
            renderer: DomRenderer::new(host.clone()).expect("a renderer on the host"),
            host,
        };
        page.says(parts);
        page
    }

    fn says(&mut self, parts: &[Part]) {
        self.renderer
            .render_frame(&commands(parts), None)
            .expect("the frame reconciled");
    }

    fn element(&self, id: u64) -> web_sys::HtmlElement {
        self.host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
            .expect("a valid selector")
            .expect("the element is in the page")
            .dyn_into()
            .expect("an HTML element")
    }

    fn is_as_wide_as(&self, width: &str) {
        let style = self.element(PARAGRAPH).style();
        let set = style.set_property("width", width);
        set.expect("a width the browser takes");
    }

    /// Which line of the paragraph the element is on, and how far from where lines begin.
    fn place(&self, id: u64) -> (f64, f64) {
        let paragraph = self.element(PARAGRAPH).get_bounding_client_rect();
        let held = self.element(id).get_bounding_client_rect();
        let line = ((held.top() - paragraph.top()) / 18.0).round();
        (line, held.left() - paragraph.left())
    }

    fn said(&self) -> String {
        self.element(PARAGRAPH).text_content().unwrap_or_default()
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.host.remove();
    }
}

#[wasm_bindgen_test]
fn a_box_that_arrives_stands_between_its_words_and_the_ones_before_it_stay_the_elements_they_were()
{
    let mut page = Page::new(&[Words("See "), Held(2, "[1]"), Words(", end.")]);
    let first = page.element(2);

    page.says(&[
        Words("See "),
        Held(2, "[1]"),
        Words(" and "),
        Held(3, "[2]"),
        Words(", end."),
    ]);

    assert_eq!(page.said(), "See [1] and [2], end.");
    assert!(first.is_same_node(Some(&page.element(2))));
}

#[wasm_bindgen_test]
fn boxes_that_change_places_stay_the_elements_they_were_each_between_its_new_words() {
    let mut page = Page::new(&[
        Words("See "),
        Held(2, "[1]"),
        Words(" and "),
        Held(3, "[2]"),
        Words("."),
    ]);
    let (first, second) = (page.element(2), page.element(3));

    page.says(&[
        Words("See "),
        Held(3, "[2]"),
        Words(" and "),
        Held(2, "[1]"),
        Words("."),
    ]);

    assert_eq!(page.said(), "See [2] and [1].");
    assert!(first.is_same_node(Some(&page.element(2))));
    assert!(second.is_same_node(Some(&page.element(3))));
}

#[wasm_bindgen_test]
fn a_box_that_leaves_takes_nothing_but_itself_out_of_the_sentence() {
    let mut page = Page::new(&[
        Words("See "),
        Held(2, "[1]"),
        Words(" and "),
        Held(3, "[2]"),
        Words("."),
    ]);
    let second = page.element(3);

    page.says(&[Words("See "), Held(3, "[2]"), Words(".")]);

    assert_eq!(page.said(), "See [2].");
    assert!(second.is_same_node(Some(&page.element(3))));
}

#[wasm_bindgen_test]
fn a_box_that_stays_beside_its_word_goes_to_the_next_line_with_it() {
    let narrow = |parts: &[Part]| {
        let page = Page::new(parts);
        page.is_as_wide_as("90px");
        page
    };
    let alone = narrow(&[Words("aaaa bbbb"), Held(2, "1")]);
    assert_eq!(alone.place(2), (1.0, 0.0), "a line of its own");

    let kept = narrow(&[Words("aaaa bbbb"), Kept(2, "1"), Words(", c")]);
    let (line, along) = kept.place(2);
    assert_eq!(line, 1.0);
    assert!(along > 10.0, "after its word, {along}");
    assert_eq!(kept.said(), "aaaa bbbb1, c");

    let apart = narrow(&[Words("aaaa bbbb "), Kept(2, "1")]);
    assert_eq!(apart.place(2), (1.0, 0.0), "a space parts them");
}

#[wasm_bindgen_test]
fn a_mark_that_touches_a_box_is_never_the_first_of_a_line() {
    let page = Page::new(&[Words("aaaa "), Held(2, "1"), Words(". cc")]);
    let height = |width: &str| {
        page.is_as_wide_as(width);
        page.element(2).get_bounding_client_rect().top()
            - page.host.get_bounding_client_rect().top()
    };
    let wide = height("400px");
    let held = page.element(2).get_bounding_client_rect();
    let host_left = page.host.get_bounding_client_rect().left();
    let just_short = format!("{}px", held.right() - host_left + 1.0);
    assert!(
        height(&just_short) > wide + 10.0,
        "the box goes down with the mark"
    );
}
