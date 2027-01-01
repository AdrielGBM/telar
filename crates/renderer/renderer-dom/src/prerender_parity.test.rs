//! A prerendered page is the page the reconcile builds: the same frame, written out as markup on a host and reconciled into a live document in the browser, comes out as the same elements with the same attributes. What lets a client adopt the page it was served instead of building it again. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use renderer_core::HeadingLevel;
use std::sync::Arc;

use geometry_core::{Rect, Size};
use platform_core::{Destination, Location};
use renderer_core::{
    Color, ConsumedKeys, Declared, DrawCommand, Element, ElementId, FixedAt, Focusable, ImageData,
    InlineBox, Link, Picture, PictureFit, Raster, RectStyle, RenderBackend, Role, Semantics, Span,
    TextStyle,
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

/// The host properties either writer may set, compared by what the browser reads them as rather than how each spelled them.
const HOST_PROPERTIES: [&str; 7] = [
    "position",
    "background-color",
    "color-scheme",
    "isolation",
    "height",
    "touch-action",
    "overflow-x",
];

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn new_host() -> web_sys::HtmlElement {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    host
}

/// Starts a frame laid out at [`PAGE_SIZE`].
fn begin_page(renderer: &mut DomRenderer) {
    renderer
        .begin_frame(PAGE_SIZE.width as u32, PAGE_SIZE.height as u32, 1.0, 0)
        .expect("a frame begins");
}

fn open(element: Element) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(element),
    }
}

fn boxed(id: u64, semantics: Semantics, layout: &str, rect: Rect) -> DrawCommand {
    open(Element::new(ElementId(id), semantics, layout, rect))
}

fn text(content: &str, rect: Rect) -> DrawCommand {
    DrawCommand::Text {
        text: Arc::from(content),
        spans: None,
        rect,
        style: Arc::new(TextStyle::new(16.0, Color::rgb(0.1, 0.1, 0.1))),
    }
}

fn fill(rect: Rect, color: Color) -> DrawCommand {
    DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::filled(color, 4.0)),
    }
}

/// The content the reconcile left in `host`, without the one editable element it keeps there for typing, which a page is served without.
fn reconciled_markup(host: &web_sys::HtmlElement) -> String {
    let copy: web_sys::Element = host
        .clone_node_with_deep(true)
        .expect("the host clones")
        .dyn_into()
        .expect("a clone of an element is one");
    let entries = copy
        .query_selector_all("[data-telar-entry]")
        .expect("a selector the browser reads");
    for index in 0..entries.length() {
        if let Some(entry) = entries.item(index) {
            let _ = copy.remove_child(&entry);
        }
    }
    copy.inner_html()
}

/// Reconciles `commands` into one host and writes them as a page into another, and checks the browser reads the two as the same document.
fn assert_same_document(commands: &[DrawCommand], clear: Option<Color>) {
    let live = new_host();
    let mut renderer = DomRenderer::new(live.clone()).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(commands, clear)
        .expect("the frame reconciled");

    let written = prerender(PAGE_SIZE, commands, clear);
    let served = new_host();
    for (name, value) in &written.host_attributes {
        served
            .set_attribute(name, value)
            .expect("a host attribute the browser takes");
    }
    served.set_inner_html(&written.markup);

    assert_eq!(reconciled_markup(&live), served.inner_html());
    for property in HOST_PROPERTIES {
        assert_eq!(
            live.style().get_property_value(property).ok(),
            served.style().get_property_value(property).ok(),
            "the host's {property}"
        );
    }
    for attribute in ["data-telar", "data-telar-document-scroll"] {
        assert_eq!(
            live.has_attribute(attribute),
            served.has_attribute(attribute),
            "the host's {attribute}"
        );
    }
    drop(renderer);
    live.remove();
    served.remove();
}

fn hero() -> ImageData {
    ImageData::linked(
        "images/hero.png",
        1200,
        800,
        &[(600, "images/hero-600w.png")],
    )
}

fn page() -> Vec<DrawCommand> {
    let full = Rect::new(0.0, 0.0, 640.0, 480.0);
    let picture = Picture {
        source: hero().linked_source().expect("a linked picture").clone(),
        width: 1200,
        height: 800,
        fit: PictureFit::Cover,
        raster: Raster::Pixel,
        priority: true,
    };
    let paragraph = Rect::new(0.0, 120.0, 640.0, 20.0);
    vec![
        fill(Rect::new(0.0, 0.0, 640.0, 40.0), Color::rgb(0.9, 0.9, 0.95)),
        boxed(
            1,
            Semantics::of(Role::Main).with_lang(platform_core::locale_tag!("es")),
            "display:flex;flex-direction:column;gap:8px;",
            full,
        ),
        boxed(
            2,
            Semantics::of(Role::Heading(HeadingLevel::One)).with_page_anchor("inicio"),
            "",
            Rect::new(0.0, 0.0, 640.0, 40.0),
        ),
        text("Hola & <bienvenidos>", Rect::new(0.0, 0.0, 640.0, 40.0)),
        DrawCommand::PopElement,
        boxed(
            3,
            Semantics::of(Role::Link(Link::to(Destination::Route(
                Location::root()
                    .segment("proyectos")
                    .with_locale(platform_core::locale_tag!("es")),
            )))),
            "",
            Rect::new(0.0, 48.0, 120.0, 20.0),
        ),
        text("Proyectos", Rect::new(0.0, 48.0, 120.0, 20.0)),
        DrawCommand::PopElement,
        boxed(
            4,
            Semantics::of(Role::Button)
                .with_label("Cambiar tema")
                .focusable(Focusable {
                    tab_stop: true,
                    consumes: ConsumedKeys::default(),
                }),
            "width:40px;height:40px;",
            Rect::new(0.0, 76.0, 40.0, 40.0),
        ),
        fill(Rect::new(0.0, 76.0, 40.0, 40.0), Color::rgb(0.2, 0.3, 0.8)),
        fill(Rect::new(10.0, 86.0, 20.0, 20.0), Color::WHITE),
        DrawCommand::PopElement,
        boxed(5, Semantics::group(), "", paragraph),
        DrawCommand::Text {
            text: Arc::from("Lee la guía completa"),
            spans: Some(Arc::from(vec![
                Span::new(0..3, Declared::default().with_font_weight(700)),
                Span::new(7..20, Declared::default())
                    .linking_to(Destination::external("https://example.com/guia").unwrap()),
            ])),
            rect: paragraph,
            style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
        },
        DrawCommand::PopElement,
        open(
            Element::new(
                ElementId(6),
                Semantics::group().with_label("Telar"),
                "width:300px;height:200px;",
                Rect::new(0.0, 148.0, 300.0, 200.0),
            )
            .showing(picture),
        ),
        DrawCommand::PopElement,
        boxed(
            7,
            Semantics::drawing().with_label("Un círculo"),
            "width:40px;height:40px;",
            Rect::new(0.0, 356.0, 40.0, 40.0),
        ),
        fill(Rect::new(0.0, 356.0, 40.0, 40.0), Color::rgb(0.8, 0.2, 0.2)),
        DrawCommand::PopElement,
        boxed(
            8,
            Semantics::group().with_label("3 comentarios sin leer"),
            "display:flex;",
            Rect::new(0.0, 404.0, 24.0, 20.0),
        ),
        boxed(9, Semantics::group(), "", Rect::new(0.0, 404.0, 24.0, 20.0)),
        text("3", Rect::new(0.0, 404.0, 24.0, 20.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        boxed(
            10,
            Semantics::group().with_label("Comando K"),
            "",
            Rect::new(32.0, 404.0, 40.0, 20.0),
        ),
        text("⌘K", Rect::new(32.0, 404.0, 40.0, 20.0)),
        DrawCommand::PopElement,
        boxed(
            13,
            Semantics::group(),
            "",
            Rect::new(80.0, 404.0, 200.0, 20.0),
        ),
        DrawCommand::Text {
            text: Arc::from("Abrió en 1931\u{FFFC}, tarde"),
            spans: Some(Arc::from(vec![
                Span::new(14..17, Declared::default()).holding(InlineBox {
                    kept_with_word: true,
                    ..InlineBox::new(10.0, 20.0, 14.0)
                }),
            ])),
            rect: Rect::new(80.0, 404.0, 200.0, 20.0),
            style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
        },
        boxed(
            14,
            Semantics::group(),
            "display:inline-flex;",
            Rect::new(180.0, 404.0, 10.0, 20.0),
        ),
        text("1", Rect::new(180.0, 404.0, 10.0, 20.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        boxed(
            11,
            Semantics::group().with_label("Capa del logo"),
            "display:flex;",
            Rect::new(0.0, 432.0, 200.0, 40.0),
        ),
        text("Logo", Rect::new(0.0, 432.0, 60.0, 20.0)),
        boxed(
            12,
            Semantics::of(Role::Button).focusable(Focusable {
                tab_stop: true,
                consumes: ConsumedKeys::default(),
            }),
            "width:40px;height:40px;",
            Rect::new(160.0, 432.0, 40.0, 40.0),
        ),
        text("Quitar", Rect::new(160.0, 432.0, 40.0, 40.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]
}

#[wasm_bindgen_test]
fn a_page_written_ahead_is_the_page_the_reconcile_builds() {
    assert_same_document(&page(), Some(Color::rgb(0.98, 0.98, 0.98)));
}

#[wasm_bindgen_test]
fn a_page_that_scrolls_as_the_document_is_written_as_one() {
    let root = Element::new(
        ElementId(10),
        Semantics::of(Role::ScrollArea),
        "display:flex;flex-direction:column;",
        Rect::new(0.0, 0.0, 400.0, 300.0),
    )
    .as_primary_scroll(true);
    let commands = [
        open(root),
        boxed(
            11,
            Semantics::of(Role::Article),
            "height:900px;",
            Rect::new(0.0, 0.0, 400.0, 900.0),
        ),
        text("Una página larga", Rect::new(0.0, 0.0, 400.0, 900.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        fill(Rect::new(0.0, 260.0, 400.0, 40.0), Color::BLACK),
    ];
    // A page is written for a host at the top left of a document nobody has scrolled yet, which is where the reconciled one has to stand too.
    let body = document().body().expect("a body");
    let _ = body.style().set_property("margin", "0");
    assert_same_document(&commands, Some(Color::rgb(0.05, 0.05, 0.1)));
    let _ = body.style().remove_property("margin");
}

#[wasm_bindgen_test]
fn every_box_names_the_box_it_stands_for() {
    let host = new_host();
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(&page(), None)
        .expect("the frame reconciled");
    let named = host
        .query_selector_all(&format!("[{ID_ATTRIBUTE}]"))
        .expect("a selector the browser reads");
    let mut ids: Vec<String> = (0..named.length())
        .filter_map(|index| named.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::Element>().ok())
        .filter_map(|element| element.get_attribute(ID_ATTRIBUTE))
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        [
            "1", "10", "11", "12", "13", "14", "2", "3", "4", "5", "6", "7", "8", "9"
        ]
    );
    drop(renderer);
    host.remove();
}

#[wasm_bindgen_test]
fn the_page_a_host_was_served_with_is_taken_over_by_the_first_frame() {
    let commands = page();
    let reference = new_host();
    let mut renderer = DomRenderer::new(reference.clone()).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
    let expected = reconciled_markup(&reference);
    drop(renderer);
    reference.remove();

    let served = new_host();
    served.set_inner_html(&prerender(PAGE_SIZE, &commands, None).markup);
    let first_served = served.first_child().expect("the served page has content");
    let mut renderer = DomRenderer::new(served.clone()).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
    assert!(
        served.contains(Some(&first_served)),
        "what the page was served with is kept once a frame takes it over"
    );
    assert_eq!(reconciled_markup(&served), expected);
    drop(renderer);
    served.remove();
}

fn box_of(host: &web_sys::HtmlElement, id: u64) -> web_sys::Element {
    host.query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("box {id} is in the document"))
}

/// What [`page`] says through its boxes read by their names, in `host`.
fn assert_read_by_their_names(host: &web_sys::HtmlElement) {
    let counter = box_of(host, 8);
    assert_eq!(counter.get_attribute("aria-label"), None);
    assert_eq!(counter.get_attribute("role"), None);
    let spoken = counter
        .first_element_child()
        .expect("the counter says its name");
    assert!(spoken.has_attribute("data-telar-spoken"));
    assert_eq!(
        spoken.text_content().as_deref(),
        Some("3 comentarios sin leer")
    );
    assert!(
        spoken.get_bounding_client_rect().width() <= 1.0,
        "the name is not shown"
    );
    assert_eq!(
        box_of(host, 9).get_attribute("aria-hidden").as_deref(),
        Some("true")
    );
    assert_eq!(
        box_of(host, 10).inner_html(),
        "<span data-telar-spoken=\"\">Comando K</span><span aria-hidden=\"true\">⌘K</span>"
    );
    let caption = box_of(host, 11)
        .last_element_child()
        .expect("the caption is painted inside the box");
    assert_eq!(caption.text_content().as_deref(), Some("Logo"));
    assert_eq!(
        caption.get_attribute("aria-hidden").as_deref(),
        Some("true")
    );
    let button = box_of(host, 12);
    assert!(
        button.closest("[aria-hidden]").ok().flatten().is_none(),
        "the button stays where a reader reaches it"
    );
    assert_eq!(button.text_content().as_deref(), Some("Quitar"));
}

/// A box read by its name in place of what it draws says the name as text a reader finds and the page does not show, and its words are skipped, whichever writer wrote it; a control inside it is not.
#[wasm_bindgen_test]
fn a_box_read_as_its_name_says_it_as_hidden_text_over_skipped_words() {
    let commands = page();
    let live = new_host();
    let mut renderer = DomRenderer::new(live.clone()).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
    assert_read_by_their_names(&live);

    let written = prerender(PAGE_SIZE, &commands, None);
    let served = new_host();
    for (name, value) in &written.host_attributes {
        served
            .set_attribute(name, value)
            .expect("a host attribute the browser takes");
    }
    served.set_inner_html(&written.markup);
    assert_read_by_their_names(&served);
    drop(renderer);
    live.remove();
    served.remove();
}

/// A reader with scripts off, and everyone until the app runs, sees the page in a window of their own size.
#[wasm_bindgen_test]
fn a_page_served_to_another_window_fills_it() {
    let whole = Rect::new(0.0, 0.0, PAGE_SIZE.width, PAGE_SIZE.height);
    let commands = [
        DrawCommand::PushElement {
            element: Arc::new(Element::new(
                ElementId(1),
                Semantics::group(),
                "display:flex;box-sizing:border-box;",
                whole,
            )),
        },
        DrawCommand::PopElement,
    ];
    let served = new_host();
    let _ = served.set_attribute("style", "position:relative;width:390px;height:700px");
    served.set_inner_html(&prerender(PAGE_SIZE, &commands, None).markup);

    let root = served.first_element_child().expect("the page has its root");
    let placed = root.get_bounding_client_rect();
    assert_eq!((placed.width(), placed.height()), (390.0, 700.0));
    served.remove();
}

/// A page the document scrolls with, over it, a layer holding a bar across its top, declared in an inset box of the page, and a panel drawn across the whole of its bottom.
fn page_under_a_bar(size: Size) -> Vec<DrawCommand> {
    let whole = Rect::new(0.0, 0.0, size.width, size.height);
    let bar = Rect::new(0.0, 0.0, size.width, 48.0);
    let layer = Element::new(
        ElementId(23),
        Semantics::group(),
        "display:flex;flex-direction:column;",
        whole,
    )
    .fixed_at(FixedAt::InPlaceOf(ElementId(22)));
    vec![
        open(
            Element::new(
                ElementId(20),
                Semantics::of(Role::ScrollArea),
                "display:flex;flex-direction:column;",
                whole,
            )
            .as_primary_scroll(true),
        ),
        boxed(
            21,
            Semantics::group(),
            "height:2400px;padding-left:40px;",
            Rect::new(0.0, 0.0, size.width, 2400.0),
        ),
        boxed(22, Semantics::group(), "position:absolute;", whole),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        open(layer),
        boxed(24, Semantics::group(), "width:100%;height:48px;", bar),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        fill(
            Rect::new(0.0, size.height - 40.0, size.width, 40.0),
            Color::BLACK,
        ),
    ]
}

/// The left edge and the width of `element`, in the viewport.
fn across(element: &web_sys::Element) -> (f64, f64) {
    let placed = element.get_bounding_client_rect();
    (placed.left(), placed.width())
}

fn serve_under_a_bar(host_style: &str) -> web_sys::HtmlElement {
    let written = prerender(PAGE_SIZE, &page_under_a_bar(PAGE_SIZE), None);
    let served = new_host();
    for (name, value) in &written.host_attributes {
        let value = match name.as_str() {
            "style" => format!("{host_style}{value}"),
            _ => value.clone(),
        };
        let _ = served.set_attribute(name, &value);
    }
    served.set_inner_html(&written.markup);
    served
}

#[wasm_bindgen_test]
fn what_is_fixed_over_a_page_served_to_another_window_is_as_wide_as_the_page() {
    let embedded = [
        "margin:30px 0 0 25px;width:390px;",
        "margin:0 60px 0 110px;",
        "",
    ];
    for host_style in embedded {
        let served = serve_under_a_bar(host_style);
        let host = across(&served);
        let panel = served.last_element_child().expect("the panel");
        assert_eq!(across(&box_of(&served, 24)), host, "the bar: {host_style}");
        assert_eq!(across(&panel), host, "the panel: {host_style}");
        served.remove();
    }
}

#[wasm_bindgen_test]
fn what_is_fixed_over_an_embedded_page_stays_where_it_is_as_the_app_takes_it_over() {
    let served = serve_under_a_bar("margin:30px 60px 0 110px;");
    let places = |host: &web_sys::HtmlElement| {
        let bar = box_of(host, 24).get_bounding_client_rect();
        (bar.left(), bar.top(), bar.width(), bar.height())
    };
    let before = places(&served);
    let size = Size::new(
        served.client_width() as f32,
        document()
            .document_element()
            .expect("a root element")
            .client_height() as f32,
    );
    let mut renderer = DomRenderer::new(served.clone()).expect("a renderer on the host");
    renderer
        .begin_frame(size.width as u32, size.height as u32, 1.0, 0)
        .expect("a frame begins");
    renderer
        .render_frame(&page_under_a_bar(size), None)
        .expect("the frame reconciled");
    assert_eq!(places(&served), before);
    drop(renderer);
    served.remove();
}
