//! A person's selection in a page whose text goes on changing: the words they selected stay selected while the text around them grows, shrinks and gains spans. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::{Rect, Size};
use renderer_core::{
    Color, Declared, Destination, DrawCommand, Element, ElementId, RenderBackend, Selecting,
    Semantics, Span, TextStyle,
};
use telar_renderer_dom::{DomRenderer, ID_ATTRIBUTE, prerender};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// The size every page here is written at.
const PAGE_SIZE: Size = Size {
    width: 800.0,
    height: 600.0,
};

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// A page of selectable paragraphs, each its words and the spans over them.
struct Page {
    host: web_sys::HtmlElement,
    renderer: DomRenderer,
}

type Paragraph<'a> = (&'a str, Vec<Span>);

fn commands(paragraphs: &[Paragraph]) -> Vec<DrawCommand> {
    commands_selecting(paragraphs, |_| Selecting::Inherited)
}

/// [`commands`] with what each paragraph, by its index, says a selection takes of it.
fn commands_selecting(
    paragraphs: &[Paragraph],
    selecting: impl Fn(usize) -> Selecting,
) -> Vec<DrawCommand> {
    let mut commands = vec![DrawCommand::PushElement {
        element: Arc::new(
            Element::new(
                ElementId(1),
                Semantics::group(),
                "display:flex;flex-direction:column;",
                Rect::new(0.0, 0.0, 400.0, 400.0),
            )
            .with_selecting(Selecting::Text),
        ),
    }];
    for (index, (text, spans)) in paragraphs.iter().enumerate() {
        let rect = Rect::new(0.0, index as f32 * 40.0, 400.0, 40.0);
        commands.extend([
            DrawCommand::PushElement {
                element: Arc::new(
                    Element::new(ElementId(index as u64 + 2), Semantics::group(), "", rect)
                        .with_selecting(selecting(index)),
                ),
            },
            DrawCommand::Text {
                text: Arc::from(*text),
                spans: (!spans.is_empty()).then(|| Arc::from(spans.as_slice())),
                rect,
                style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
            },
            DrawCommand::PopElement,
        ]);
    }
    commands.push(DrawCommand::PopElement);
    commands
}

impl Page {
    fn serving(markup: &str) -> Self {
        let host: web_sys::HtmlElement = document()
            .create_element("div")
            .expect("a host element")
            .dyn_into()
            .expect("a div is an HTML element");
        host.set_inner_html(markup);
        document()
            .body()
            .expect("a body")
            .append_child(host.as_ref())
            .expect("the host went into the page");
        Self {
            renderer: DomRenderer::new(host.clone()).expect("a renderer on the host"),
            host,
        }
    }

    fn new(paragraphs: &[Paragraph]) -> Self {
        let mut page = Self::serving("");
        page.says(paragraphs);
        page
    }

    fn says(&mut self, paragraphs: &[Paragraph]) {
        self.renderer
            .render_frame(&commands(paragraphs), None)
            .expect("the frame reconciled");
    }

    fn paragraph(&self, index: usize) -> web_sys::Element {
        self.host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{}\"]", index + 2))
            .expect("a valid selector")
            .expect("the paragraph is in the page")
    }

    /// Selects from the start of `from` to the end of `to`, words of the page's first and `last` paragraph.
    fn select(&self, from: &str, last: usize, to: &str) {
        let (start, start_at) = place_of(&self.paragraph(0), from, false);
        let (end, end_at) = place_of(&self.paragraph(last), to, true);
        selection()
            .set_base_and_extent(&start, start_at, &end, end_at)
            .expect("the words are selected");
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = selection().remove_all_ranges();
        self.host.remove();
    }
}

fn selection() -> web_sys::Selection {
    web_sys::window()
        .unwrap()
        .get_selection()
        .unwrap()
        .expect("the page has a selection")
}

fn selected() -> String {
    String::from(selection().to_string())
}

/// The text node inside `element` holding `words`, and where they start in it, or end with `after`.
fn place_of(element: &web_sys::Element, words: &str, after: bool) -> (web_sys::Node, u32) {
    let mut waiting: Vec<web_sys::Node> = vec![element.clone().into()];
    while let Some(node) = waiting.pop() {
        if node.node_type() == web_sys::Node::TEXT_NODE {
            let said = node.node_value().unwrap_or_default();
            if let Some(at) = said.find(words) {
                let end = if after { at + words.len() } else { at };
                return (node, said[..end].encode_utf16().count() as u32);
            }
        }
        let children = node.child_nodes();
        waiting.extend(
            (0..children.length())
                .rev()
                .filter_map(|i| children.item(i)),
        );
    }
    panic!("no text in the paragraph says {words:?}");
}

fn bold(range: std::ops::Range<u32>) -> Span {
    Span::new(range, Declared::default().with_font_weight(700))
}

fn link(range: std::ops::Range<u32>) -> Span {
    Span::new(range, Declared::default())
        .linking_to(Destination::external("https://example.com").unwrap())
}

#[wasm_bindgen_test]
fn words_stay_selected_while_their_paragraph_grows() {
    let mut page = Page::new(&[("Some words arr", vec![])]);
    page.select("words", 0, "words");

    page.says(&[("Some words arrive", vec![])]);
    page.says(&[("Some words arrive in pieces", vec![])]);

    assert_eq!(selected(), "words");
}

#[wasm_bindgen_test]
fn words_stay_selected_while_their_paragraph_grows_spans_and_links_after_them() {
    let mut page = Page::new(&[("A bold word", vec![bold(2..6)])]);
    page.select("bold", 0, "wor");
    assert_eq!(selected(), "bold wor");

    page.says(&[("A bold word, a li", vec![bold(2..6)])]);
    page.says(&[(
        "A bold word, a link and more",
        vec![bold(2..6), link(15..19)],
    )]);
    page.says(&[(
        "A bold word, a link and more words",
        vec![bold(2..6), link(15..19), bold(29..34)],
    )]);

    assert_eq!(selected(), "bold wor");
}

#[wasm_bindgen_test]
fn words_inside_a_link_stay_selected_while_the_link_grows() {
    let mut page = Page::new(&[("See the guide", vec![link(4..13)])]);
    page.select("the", 0, "gui");

    page.says(&[("See the guide to it", vec![link(4..19)])]);

    assert_eq!(selected(), "the gui");
}

#[wasm_bindgen_test]
fn words_stay_selected_when_the_text_before_them_changes() {
    let mut page = Page::new(&[("3 files read 🎉 so far", vec![])]);
    page.select("so", 0, "far");

    page.says(&[("12 files read 🎊 so far", vec![])]);

    assert_eq!(selected(), "so far");
}

#[wasm_bindgen_test]
fn a_selection_over_two_paragraphs_stays_when_the_first_grows_and_a_third_arrives() {
    let mut page = Page::new(&[("First one", vec![]), ("Second one", vec![])]);
    page.select("one", 1, "Second");
    let before = selected();
    assert!(before.starts_with("one") && before.ends_with("Second"));

    page.says(&[
        ("First one", vec![]),
        ("Second one grown", vec![]),
        ("Third", vec![]),
    ]);

    assert_eq!(selected(), before);
}

#[wasm_bindgen_test]
fn words_selected_in_a_served_page_stay_selected_as_the_app_takes_it_over() {
    let served = prerender(
        PAGE_SIZE,
        &commands(&[("Served words here", vec![bold(0..6)])]),
        None,
    );
    let mut page = Page::serving(&served.markup);
    page.select("Served", 0, "words");

    page.says(&[("Served words here and more", vec![bold(0..6)])]);

    assert_eq!(selected(), "Served words");
}

#[wasm_bindgen_test]
fn what_a_page_shows_after_any_changes_is_what_it_would_show_drawn_at_once() {
    let steps: [Paragraph; 6] = [
        ("Plain", vec![]),
        ("Plain and bold", vec![bold(10..14)]),
        ("A link and bold", vec![link(2..6), bold(11..15)]),
        ("", vec![]),
        ("ñandú 🎉 link", vec![link(12..16)]),
        ("ñandú 🎊 link", vec![link(12..16)]),
    ];
    let mut page = Page::new(&[("Start", vec![])]);
    for step in steps {
        page.says(std::slice::from_ref(&step));
        let at_once = Page::new(&[step]);
        assert_eq!(
            page.paragraph(0).inner_html(),
            at_once.paragraph(0).inner_html()
        );
    }
}

#[wasm_bindgen_test]
fn a_drag_takes_nothing_of_a_box_left_out_of_the_block_and_all_of_one_taken_whole() {
    let lines: [Paragraph; 3] = [("let total = 0;", vec![]), ("1", vec![]), ("@ada", vec![])];
    let mut page = Page::new(&lines);
    page.renderer
        .render_frame(
            &commands_selecting(&lines, |index| match index {
                1 => Selecting::Nothing,
                2 => Selecting::Whole,
                _ => Selecting::Inherited,
            }),
            None,
        )
        .expect("the frame reconciled");

    let taken = [1, 2].map(|index| {
        web_sys::window()
            .unwrap()
            .get_computed_style(&page.paragraph(index))
            .unwrap()
            .expect("the paragraph is styled")
            .get_property_value("user-select")
            .unwrap()
    });

    assert_eq!(taken, ["none", "all"]);
}
