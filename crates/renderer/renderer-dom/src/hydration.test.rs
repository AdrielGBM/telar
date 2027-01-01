//! A page served prerendered is taken over in place: the first frame keeps every element the page was served with that is still the box it names, patches what differs where it stands, and rebuilds only a subtree that no longer fits. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use renderer_core::HeadingLevel;
use std::cell::RefCell;
use std::sync::Arc;

use geometry_core::{Rect, Size};
use platform_core::{
    ColorScheme, Delivery, Destination, Event, EventHandler, Key, KeyPress, Location, NamedKey,
    Platform, WindowConfig,
};
use platform_web::{PageNames, WebPlatform, WebPlatformConfig, WebWindow};
use renderer_core::{
    Color, Declared, DrawCommand, Element, ElementId, Focusable, InlineBox, Link, RectStyle,
    RenderBackend, Role, Semantics, Span, TextStyle,
};
use telar_renderer_dom::{
    DomRenderer, ID_ATTRIBUTE, Prerendered, Reader, Written, fit_to_readers, prerender,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// The size every page here is written at.
const PAGE_SIZE: Size = Size {
    width: 800.0,
    height: 600.0,
};

thread_local! {
    static RECORDED: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static SURFACE: RefCell<Option<Surface>> = const { RefCell::new(None) };
}

struct Surface {
    host: web_sys::HtmlElement,
    renderer: Option<DomRenderer>,
}

struct Recorder;

impl EventHandler<WebWindow> for Recorder {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        RECORDED.with(|recorded| recorded.borrow_mut().push(event));
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

fn window() -> web_sys::Window {
    web_sys::window().expect("a window")
}

fn document() -> web_sys::Document {
    window().document().expect("a document")
}

/// One host for the whole page, first in a margin-less body as the generated page has it, because the platform's listeners are per page.
fn host() -> web_sys::HtmlElement {
    if let Some(host) = SURFACE.with(|surface| surface.borrow().as_ref().map(|s| s.host.clone())) {
        return host;
    }
    let body = document().body().expect("a body");
    let _ = body.style().set_property("margin", "0");
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    body.insert_before(host.as_ref(), body.first_child().as_ref())
        .expect("the host went into the page");
    let config = WebPlatformConfig {
        host: None,
        autofocus: false,
        owns_gestures: false,
        holds_finger: || false,
        owns_scroll: true,
        owns_context_menu: false,
        owns_keyboard: false,
        delivery: Delivery::Document,
        location: None,
        page: PageNames::default(),
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), Recorder)
        .expect("the platform mounted");
    SURFACE.with(|surface| {
        *surface.borrow_mut() = Some(Surface {
            host: host.clone(),
            renderer: None,
        })
    });
    host
}

/// Writes `commands` as a page and serves it in the host, as a browser parses it before the app has loaded. Whatever renderer took over the last page goes first.
fn serve(commands: &[DrawCommand], clear: Option<Color>) -> web_sys::HtmlElement {
    let host = host();
    SURFACE.with(|surface| {
        if let Some(surface) = surface.borrow_mut().as_mut() {
            surface.renderer = None;
        }
    });
    window().scroll_to_with_x_and_y(0.0, 0.0);
    for name in ["style", "data-telar", "data-telar-document-scroll"] {
        let _ = host.remove_attribute(name);
    }
    let written = prerender(PAGE_SIZE, commands, clear);
    for (name, value) in &written.host_attributes {
        host.set_attribute(name, value)
            .expect("a host attribute the browser takes");
    }
    host.set_inner_html(&written.markup);
    host
}

/// Starts a renderer on the served host and draws `commands` as its first frame.
fn take_over(commands: &[DrawCommand], clear: Option<Color>) {
    let host = host();
    let mut renderer = DomRenderer::new(host).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(commands, clear)
        .expect("the frame reconciled");
    SURFACE.with(|surface| {
        if let Some(surface) = surface.borrow_mut().as_mut() {
            surface.renderer = Some(renderer);
        }
    });
}

/// What `commands` become in a host nobody served anything, which is what a taken-over page has to end up as.
fn built_from_nothing(commands: &[DrawCommand], clear: Option<Color>) -> String {
    let fresh: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(fresh.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(fresh.clone()).expect("a renderer on the host");
    begin_page(&mut renderer);
    renderer
        .render_frame(commands, clear)
        .expect("the frame reconciled");
    let markup = without_entry(&fresh);
    drop(renderer);
    fresh.remove();
    markup
}

/// The host's content without the editable element the reconcile keeps for typing, which a page is served without.
fn without_entry(host: &web_sys::HtmlElement) -> String {
    let copy: web_sys::Element = host
        .clone_node_with_deep(true)
        .expect("the host clones")
        .dyn_into()
        .expect("a clone of an element is one");
    if let Ok(Some(entry)) = copy.query_selector(":scope > [data-telar-entry]") {
        entry.remove();
    }
    copy.inner_html()
}

fn element(id: u64) -> web_sys::Element {
    host()
        .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("box {id} is in the document"))
}

fn same(a: &web_sys::Node, b: &web_sys::Node) -> bool {
    a.is_same_node(Some(b))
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

const MAIN: u64 = 1;
const HEADING: u64 = 2;
const LINK: u64 = 3;
const BUTTON: u64 = 4;
const PARAGRAPH: u64 = 5;
const DRAWING: u64 = 6;
const STAMP: u64 = 7;
const COUNTER: u64 = 8;
const DIGIT: u64 = 9;
const CHORD: u64 = 10;
const LAYER: u64 = 11;
const REMOVE: u64 = 12;
const SENTENCE: u64 = 13;
const NOTE: u64 = 14;

/// What can change between the page that was written and the frame that takes it over.
struct Variant {
    heading: &'static str,
    gap: &'static str,
    button_label: &'static str,
    link: Role,
    link_holds_stamp: bool,
    counter: &'static str,
}

const WRITTEN: Variant = Variant {
    heading: "Hola & <bienvenidos>",
    gap: "gap:8px;",
    button_label: "Cambiar tema",
    link: Role::Link(Link { destination: None }),
    link_holds_stamp: false,
    counter: "3 comentarios sin leer",
};

/// A page with every kind of thing a host holds: paint at its own level, boxes inside boxes, a box's own text, a paragraph cut at its spans and one with a box among its words, paint inside a box that is not a box, a drawing, and boxes read by their names in place of what they draw.
fn page(variant: &Variant) -> Vec<DrawCommand> {
    let full = Rect::new(0.0, 0.0, 640.0, 480.0);
    let paragraph = Rect::new(0.0, 120.0, 640.0, 20.0);
    let link_semantics = match &variant.link {
        Role::Link(_) => Semantics::of(Role::Link(Link::to(Destination::Route(
            Location::root().segment("proyectos"),
        ))))
        .focusable(Focusable {
            tab_stop: true,
            consumes: Role::Link(Link::default()).consumed_keys(),
        }),
        role => Semantics::of(role.clone()),
    };
    let mut commands = vec![
        fill(Rect::new(0.0, 0.0, 640.0, 40.0), Color::rgb(0.9, 0.9, 0.95)),
        boxed(
            MAIN,
            Semantics::of(Role::Main).with_lang(platform_core::locale_tag!("es")),
            &format!("display:flex;flex-direction:column;{}", variant.gap),
            full,
        ),
        boxed(
            HEADING,
            Semantics::of(Role::Heading(HeadingLevel::One)).with_page_anchor("inicio"),
            "",
            Rect::new(0.0, 0.0, 640.0, 40.0),
        ),
        text(variant.heading, Rect::new(0.0, 0.0, 640.0, 40.0)),
        DrawCommand::PopElement,
        boxed(LINK, link_semantics, "", Rect::new(0.0, 48.0, 120.0, 20.0)),
    ];
    if variant.link_holds_stamp {
        commands.extend([
            boxed(
                STAMP,
                Semantics::group(),
                "width:10px;height:10px;",
                Rect::new(0.0, 48.0, 10.0, 10.0),
            ),
            DrawCommand::PopElement,
        ]);
    } else {
        commands.push(text("Proyectos", Rect::new(0.0, 48.0, 120.0, 20.0)));
    }
    commands.extend([
        DrawCommand::PopElement,
        boxed(
            BUTTON,
            Semantics::of(Role::Button)
                .with_label(variant.button_label)
                .focusable(Focusable {
                    tab_stop: true,
                    consumes: Role::Button.consumed_keys(),
                }),
            "width:40px;height:40px;",
            Rect::new(0.0, 76.0, 40.0, 40.0),
        ),
        fill(Rect::new(0.0, 76.0, 40.0, 40.0), Color::rgb(0.2, 0.3, 0.8)),
        fill(Rect::new(10.0, 86.0, 20.0, 20.0), Color::WHITE),
        DrawCommand::PopElement,
        boxed(PARAGRAPH, Semantics::group(), "", paragraph),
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
        boxed(
            DRAWING,
            Semantics::drawing().with_label("Un círculo"),
            "width:40px;height:40px;",
            Rect::new(0.0, 356.0, 40.0, 40.0),
        ),
        fill(Rect::new(0.0, 356.0, 40.0, 40.0), Color::rgb(0.8, 0.2, 0.2)),
        DrawCommand::PopElement,
        boxed(
            COUNTER,
            Semantics::group().with_label(variant.counter),
            "display:flex;",
            Rect::new(0.0, 404.0, 24.0, 20.0),
        ),
        boxed(
            DIGIT,
            Semantics::group(),
            "",
            Rect::new(0.0, 404.0, 24.0, 20.0),
        ),
        text("3", Rect::new(0.0, 404.0, 24.0, 20.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        boxed(
            CHORD,
            Semantics::group().with_label("Comando K"),
            "",
            Rect::new(32.0, 404.0, 40.0, 20.0),
        ),
        text("⌘K", Rect::new(32.0, 404.0, 40.0, 20.0)),
        DrawCommand::PopElement,
        boxed(
            SENTENCE,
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
            NOTE,
            Semantics::group(),
            "display:inline-flex;",
            Rect::new(180.0, 404.0, 10.0, 20.0),
        ),
        text("1", Rect::new(180.0, 404.0, 10.0, 20.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        boxed(
            LAYER,
            Semantics::group().with_label("Capa del logo"),
            "display:flex;",
            Rect::new(0.0, 432.0, 200.0, 40.0),
        ),
        text("Logo", Rect::new(0.0, 432.0, 60.0, 20.0)),
        boxed(
            REMOVE,
            Semantics::of(Role::Button).focusable(Focusable {
                tab_stop: true,
                consumes: Role::Button.consumed_keys(),
            }),
            "width:40px;height:40px;",
            Rect::new(160.0, 432.0, 40.0, 40.0),
        ),
        text("Quitar", Rect::new(160.0, 432.0, 40.0, 40.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);
    commands
}

const CLEAR: Option<Color> = Some(Color::rgb(0.98, 0.98, 0.98));

/// Every node inside the host, in document order.
fn nodes_in(host: &web_sys::HtmlElement) -> Vec<web_sys::Node> {
    fn walk(node: &web_sys::Node, out: &mut Vec<web_sys::Node>) {
        let children = node.child_nodes();
        for index in 0..children.length() {
            if let Some(child) = children.item(index) {
                out.push(child.clone());
                walk(&child, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(host.as_ref(), &mut out);
    out
}

#[wasm_bindgen_test]
fn every_node_the_page_was_served_with_is_the_one_the_first_frame_keeps() {
    let commands = page(&WRITTEN);
    let host = serve(&commands, CLEAR);
    let served = nodes_in(&host);
    assert!(served.len() > 10, "{}", host.inner_html());

    take_over(&commands, CLEAR);

    let kept: Vec<web_sys::Node> = nodes_in(&host)
        .into_iter()
        .filter(|node| {
            !node
                .dyn_ref::<web_sys::Element>()
                .is_some_and(|element| element.has_attribute("data-telar-entry"))
        })
        .collect();
    assert_eq!(kept.len(), served.len(), "{}", host.inner_html());
    for (kept, served) in kept.iter().zip(&served) {
        assert!(same(kept, served), "{:?} was replaced", served.node_name());
    }
    assert_eq!(without_entry(&host), built_from_nothing(&commands, CLEAR));
}

/// Watches everything under the host but the host itself, and reports what changed as `kind target-name`.
struct Watch {
    observer: web_sys::MutationObserver,
    _callback: Closure<dyn FnMut()>,
}

impl Watch {
    fn start(host: &web_sys::HtmlElement) -> Self {
        let callback = Closure::<dyn FnMut()>::new(|| {});
        let observer =
            web_sys::MutationObserver::new(callback.as_ref().unchecked_ref()).expect("an observer");
        let options = web_sys::MutationObserverInit::new();
        options.set_child_list(true);
        options.set_subtree(true);
        options.set_attributes(true);
        options.set_character_data(true);
        observer
            .observe_with_options(host.as_ref(), &options)
            .expect("observing the host");
        Self {
            observer,
            _callback: callback,
        }
    }

    fn changes(self, host: &web_sys::HtmlElement) -> Vec<String> {
        let records = self.observer.take_records();
        self.observer.disconnect();
        let mut changes = Vec::new();
        for record in records.iter() {
            let record: web_sys::MutationRecord = record.unchecked_into();
            let Some(target) = record.target() else {
                continue;
            };
            let kind = record.type_();
            if kind == "childList" {
                let added = record.added_nodes();
                let only_the_entry = record.removed_nodes().length() == 0
                    && (0..added.length())
                        .filter_map(|i| added.item(i))
                        .all(|node| {
                            node.dyn_ref::<web_sys::Element>()
                                .is_some_and(|element| element.has_attribute("data-telar-entry"))
                        });
                if same(&target, host.as_ref()) && only_the_entry {
                    continue;
                }
            }
            if kind == "attributes" && same(&target, host.as_ref()) {
                continue;
            }
            changes.push(format!(
                "{kind} {} {}",
                target.node_name(),
                record.attribute_name().unwrap_or_default()
            ));
        }
        changes
    }
}

#[wasm_bindgen_test]
fn a_clean_take_over_changes_nothing_inside_the_host() {
    let commands = page(&WRITTEN);
    let host = serve(&commands, CLEAR);
    let watch = Watch::start(&host);
    take_over(&commands, CLEAR);
    assert_eq!(watch.changes(&host), Vec::<String>::new());
}

/// A title as large as the surface is wide, a button and a drawing of one, in the colors of `scheme`.
fn adapting(reader: Reader) -> (Vec<DrawCommand>, Option<Color>) {
    let (ink, surface) = match reader.scheme {
        ColorScheme::Light => (Color::BLACK, Color::WHITE),
        ColorScheme::Dark => (Color::WHITE, Color::BLACK),
    };
    let width = reader.width as f32;
    let row = |y: f32| Rect::new(0.0, y, width, 40.0);
    let commands = vec![
        boxed(
            MAIN,
            Semantics::of(Role::Main),
            "display:flex;flex-direction:column;",
            Rect::new(0.0, 0.0, width, 120.0),
        ),
        boxed(
            HEADING,
            Semantics::of(Role::Heading(HeadingLevel::One)),
            "",
            row(0.0),
        ),
        DrawCommand::Text {
            text: Arc::from("Hola"),
            spans: None,
            rect: row(0.0),
            style: Arc::new(TextStyle::new(width / 20.0, ink)),
        },
        DrawCommand::PopElement,
        boxed(
            DRAWING,
            Semantics::drawing(),
            &format!("width:{width}px;height:40px;"),
            row(40.0),
        ),
        fill(row(40.0), ink),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ];
    (commands, Some(surface))
}

fn written_for(reader: Reader) -> Prerendered {
    let (commands, clear) = adapting(reader);
    let size = Size {
        width: reader.width as f32,
        ..PAGE_SIZE
    };
    prerender(size, &commands, clear)
}

/// How the browser shows what an adapting page is drawn with.
fn shown() -> [String; 5] {
    let style = |element: &web_sys::Element, property: &str| {
        let style = window().get_computed_style(element).ok().flatten();
        let style = style.expect("a computed style");
        style.get_property_value(property).expect("a property")
    };
    let shape = element(DRAWING).first_element_child().expect("a shape");
    [
        style(host().as_ref(), "background-color"),
        style(&element(HEADING), "font-size"),
        style(&element(HEADING), "color"),
        style(&shape, "width"),
        style(&shape, "fill"),
    ]
}

/// Serves an adapting page written for somebody narrower or wider than whoever this browser is, in the other scheme, and hands it over: it shows this browser's own from the start, and the first frame moves nothing.
fn take_over_a_page_for_another(own_width: impl Fn(u32) -> u32) {
    let inner = window().inner_width().expect("a width");
    let width = inner.as_f64().expect("a number") as u32;
    let prefers_dark = window().match_media("(prefers-color-scheme:dark)");
    let is_dark = prefers_dark
        .ok()
        .flatten()
        .is_some_and(|dark| dark.matches());
    let (scheme, other) = match is_dark {
        true => (ColorScheme::Dark, ColorScheme::Light),
        false => (ColorScheme::Light, ColorScheme::Dark),
    };
    let here = Reader { scheme, width };
    let own = Reader {
        scheme: other,
        width: own_width(width),
    };
    let readers = [
        here,
        Reader {
            scheme: own.scheme,
            ..here
        },
        Reader {
            width: own.width,
            ..here
        },
    ];
    let pages: Vec<(Reader, Prerendered, String)> = readers
        .into_iter()
        .map(|reader| {
            let page = written_for(reader);
            let host = page.host_attributes_html();
            (reader, page, host)
        })
        .collect();
    let others: Vec<(Reader, Written)> = pages
        .iter()
        .map(|(reader, page, host_attributes)| {
            let written = Written {
                host_attributes,
                head: &page.head,
                markup: &page.markup,
            };
            (*reader, written)
        })
        .collect();
    let (commands, clear) = adapting(here);
    serve(&commands, clear);
    let wanted = shown();

    let page = written_for(own);
    let host_attributes = page.host_attributes_html();
    let written = Written {
        host_attributes: &host_attributes,
        head: &page.head,
        markup: &page.markup,
    };
    let fitted = fit_to_readers(written, own, &others);
    assert_eq!(fitted.misfits, []);
    let (own_commands, own_clear) = adapting(own);
    let host = serve(&own_commands, own_clear);
    assert_ne!(shown(), wanted, "the page is written for somebody else");
    let head = document().head().expect("a head");
    head.insert_adjacent_html("afterbegin", &fitted.stylesheet)
        .expect("the stylesheet went into the page");
    assert_eq!(shown(), wanted, "{}", fitted.stylesheet);

    let served = nodes_in(&host);
    let watch = Watch::start(&host);
    take_over(&commands, clear);
    let changes = watch.changes(&host);
    assert_eq!(shown(), wanted, "the first frame shows what the page did");
    assert!(
        changes
            .iter()
            .all(|change| change.starts_with("attributes")),
        "{changes:?}"
    );
    for (kept, served) in nodes_in(&host).iter().zip(&served) {
        assert!(same(kept, served), "{:?} was replaced", served.node_name());
    }
    assert!(
        document().get_element_by_id("telar-readers").is_none(),
        "a rule left behind would be over whatever the app draws next"
    );
    assert_eq!(without_entry(&host), built_from_nothing(&commands, clear));
}

#[wasm_bindgen_test]
fn a_page_written_for_a_wider_reader_shows_this_one_theirs_before_and_after() {
    take_over_a_page_for_another(|width| width + 400);
}

#[wasm_bindgen_test]
fn a_page_written_for_a_narrower_reader_shows_this_one_theirs_before_and_after() {
    take_over_a_page_for_another(|width| width / 2);
}

#[wasm_bindgen_test]
fn what_the_frame_says_differently_is_patched_where_it_stands() {
    let host = serve(&page(&WRITTEN), CLEAR);
    let heading = element(HEADING);
    let heading_text = heading.first_child().expect("the heading's text");
    let button = element(BUTTON);
    let main = element(MAIN);
    let spoken = element(COUNTER)
        .first_child()
        .and_then(|name| name.first_child())
        .expect("the counter's name");
    button
        .set_attribute("aria-hidden", "true")
        .expect("an attribute");

    let commands = page(&Variant {
        heading: "Hello & <welcome>",
        gap: "gap:16px;",
        button_label: "Change theme",
        counter: "3 unread comments",
        ..WRITTEN
    });
    let watch = Watch::start(&host);
    take_over(&commands, CLEAR);
    let changes = watch.changes(&host);

    assert!(same(&element(HEADING), &heading));
    assert!(same(&element(BUTTON), &button));
    assert!(same(&element(MAIN), &main));
    assert!(
        same(
            &element(HEADING).first_child().expect("the heading's text"),
            &heading_text
        ),
        "the text is rewritten in its own node, so a selection inside it survives"
    );
    assert_eq!(heading.text_content().as_deref(), Some("Hello & <welcome>"));
    assert!(same(
        &element(COUNTER)
            .first_child()
            .and_then(|name| name.first_child())
            .expect("the counter's name"),
        &spoken
    ));
    assert_eq!(spoken.text_content().as_deref(), Some("3 unread comments"));
    assert_eq!(
        button.get_attribute("aria-label").as_deref(),
        Some("Change theme")
    );
    assert_eq!(button.get_attribute("aria-hidden"), None);
    assert!(
        main.get_attribute("style")
            .unwrap_or_default()
            .contains("gap:16px"),
        "{:?}",
        main.get_attribute("style")
    );
    assert!(
        changes
            .iter()
            .all(|change| !change.starts_with("childList")),
        "{changes:?}"
    );
    assert_eq!(without_entry(&host), built_from_nothing(&commands, CLEAR));
}

#[wasm_bindgen_test]
fn a_box_served_as_another_element_is_rebuilt_alone() {
    let served_as = Variant {
        link: Role::Button,
        link_holds_stamp: true,
        ..WRITTEN
    };
    let host = serve(&page(&served_as), CLEAR);
    let served_link = element(LINK);
    let stamp = element(STAMP);
    let heading = element(HEADING);
    let button = element(BUTTON);
    let main = element(MAIN);
    assert_eq!(served_link.local_name(), "button");

    let commands = page(&WRITTEN);
    take_over(&commands, CLEAR);

    let link = element(LINK);
    assert_eq!(link.local_name(), "a");
    assert!(!same(&link, &served_link));
    assert!(!host.contains(Some(served_link.as_ref())));
    assert!(!host.contains(Some(stamp.as_ref())));
    assert!(same(&element(HEADING), &heading));
    assert!(same(&element(BUTTON), &button));
    assert!(same(&element(MAIN), &main));
    assert_eq!(without_entry(&host), built_from_nothing(&commands, CLEAR));
}

#[wasm_bindgen_test]
fn a_box_served_under_another_parent_is_rebuilt_where_it_belongs() {
    let served_as = Variant {
        link_holds_stamp: true,
        ..WRITTEN
    };
    let host = serve(&page(&served_as), CLEAR);
    let stamp = element(STAMP);
    let link = element(LINK);
    let mut commands = page(&WRITTEN);
    let after_button = commands
        .iter()
        .position(|command| matches!(command, DrawCommand::PushElement { element } if element.id.0 == PARAGRAPH))
        .expect("the paragraph opens");
    commands.splice(
        after_button..after_button,
        [
            boxed(
                STAMP,
                Semantics::group(),
                "width:10px;height:10px;",
                Rect::new(0.0, 120.0, 10.0, 10.0),
            ),
            DrawCommand::PopElement,
        ],
    );
    take_over(&commands, CLEAR);

    let moved = element(STAMP);
    assert!(!same(&moved, &stamp));
    assert!(same(
        &moved.parent_node().expect("in the document"),
        element(MAIN).as_ref()
    ));
    assert!(same(&element(LINK), &link));
    assert_eq!(without_entry(&host), built_from_nothing(&commands, CLEAR));
}

fn click(target: &web_sys::HtmlElement) -> bool {
    let init = web_sys::MouseEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event =
        web_sys::MouseEvent::new_with_mouse_event_init_dict("click", &init).expect("a click");
    let was_prevented = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = was_prevented.clone();
    let stop = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        seen.set(event.default_prevented());
        event.prevent_default();
    });
    document()
        .add_event_listener_with_callback("click", stop.as_ref().unchecked_ref())
        .expect("listening");
    target.dispatch_event(&event).expect("dispatched");
    document()
        .remove_event_listener_with_callback("click", stop.as_ref().unchecked_ref())
        .expect("no longer listening");
    was_prevented.get()
}

async fn next_frames() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 50);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn recorded() -> Vec<Event> {
    RECORDED.with(|recorded| std::mem::take(&mut *recorded.borrow_mut()))
}

#[wasm_bindgen_test]
async fn a_link_and_the_keyboard_work_on_a_page_taken_over() {
    let commands = page(&WRITTEN);
    serve(&commands, CLEAR);
    let link: web_sys::HtmlElement = element(LINK).dyn_into().expect("an HTML element");
    let button: web_sys::HtmlElement = element(BUTTON).dyn_into().expect("an HTML element");
    take_over(&commands, CLEAR);
    next_frames().await;
    recorded();

    assert!(click(&link), "a plain click on a route link is the app's");
    next_frames().await;
    assert!(
        recorded()
            .iter()
            .any(|event| matches!(event, Event::BoxActivated { box_id, .. } if *box_id == renderer_core::ElementId(LINK)))
    );

    button.focus().expect("the button takes focus");
    let init = web_sys::KeyboardEventInit::new();
    init.set_key("Enter");
    init.set_bubbles(true);
    init.set_cancelable(true);
    let enter =
        web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).expect("a key");
    button.dispatch_event(&enter).expect("dispatched");
    assert!(
        enter.default_prevented(),
        "the button keeps the Enter it declared"
    );
    next_frames().await;
    let events = recorded();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::BoxFocused { box_id } if *box_id == renderer_core::ElementId(BUTTON))),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::KeyPressed(KeyPress {
                key: Key::Named(NamedKey::Enter),
                ..
            })
        )),
        "{events:?}"
    );
    button.blur().expect("the button lets go");
}

const PAGE: u64 = 20;
const TOP_LINK: u64 = 21;
const PANE: u64 = 22;
const PANE_CONTENT: u64 = 23;
const TAIL: u64 = 24;

/// A page that scrolls as the document, with a link at its top and a pane that scrolls itself.
fn long_page() -> Vec<DrawCommand> {
    vec![
        open(
            Element::new(
                ElementId(PAGE),
                Semantics::of(Role::ScrollArea),
                "display:flex;flex-direction:column;",
                Rect::new(0.0, 0.0, 400.0, 300.0),
            )
            .as_primary_scroll(true),
        ),
        boxed(
            TOP_LINK,
            Semantics::of(Role::Link(Link::to(Destination::Route(
                Location::root().segment("arriba"),
            ))))
            .focusable(Focusable {
                tab_stop: true,
                consumes: Role::Link(Link::default()).consumed_keys(),
            }),
            "height:20px;",
            Rect::new(0.0, 0.0, 400.0, 20.0),
        ),
        text("Arriba", Rect::new(0.0, 0.0, 400.0, 20.0)),
        DrawCommand::PopElement,
        boxed(
            PANE,
            Semantics::of(Role::ScrollArea),
            "height:100px;overflow:auto;",
            Rect::new(0.0, 20.0, 400.0, 100.0),
        ),
        boxed(
            PANE_CONTENT,
            Semantics::group(),
            "height:600px;",
            Rect::new(0.0, 20.0, 400.0, 600.0),
        ),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        boxed(
            TAIL,
            Semantics::of(Role::Article),
            "height:4000px;",
            Rect::new(0.0, 120.0, 400.0, 4000.0),
        ),
        text("Una página larga", Rect::new(0.0, 120.0, 400.0, 4000.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]
}

#[wasm_bindgen_test]
async fn the_reader_s_scroll_and_focus_survive_the_take_over() {
    let commands = long_page();
    let host = serve(&commands, CLEAR);
    let link: web_sys::HtmlElement = element(TOP_LINK).dyn_into().expect("an HTML element");
    link.focus().expect("the link takes focus");
    window().scroll_to_with_x_and_y(0.0, 600.0);
    let pane = element(PANE);
    pane.set_scroll_top(50);
    assert_eq!(window().scroll_y().unwrap_or_default(), 600.0);
    assert_eq!(pane.scroll_top(), 50);
    next_frames().await;
    recorded();

    take_over(&commands, CLEAR);
    next_frames().await;

    assert_eq!(window().scroll_y().unwrap_or_default(), 600.0);
    assert_eq!(element(PANE).scroll_top(), 50);
    assert!(same(element(PANE).as_ref(), pane.as_ref()));
    let active = document().active_element().expect("something has focus");
    assert!(same(active.as_ref(), link.as_ref()));
    let events = recorded();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::BoxFocused { box_id } if *box_id == renderer_core::ElementId(TOP_LINK))),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::BoxScrolled { box_id, y, .. } if *box_id == renderer_core::ElementId(PANE) && *y == 50.0
        )),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::BoxScrolled { box_id, y, .. } if *box_id == renderer_core::ElementId(PAGE) && *y == 600.0
        )),
        "{events:?}"
    );
    link.blur().expect("the link lets go");
    drop(host);
}

#[wasm_bindgen_test]
fn a_host_served_scrolling_as_the_document_is_given_back_without_the_overrides() {
    let commands = long_page();
    let host = serve(&commands, CLEAR);
    assert_eq!(
        host.style().get_property_value("height").ok().as_deref(),
        Some("auto")
    );
    take_over(&commands, CLEAR);
    SURFACE.with(|surface| {
        if let Some(surface) = surface.borrow_mut().as_mut() {
            surface.renderer = None;
        }
    });
    assert_eq!(
        host.style().get_property_value("height").ok().as_deref(),
        Some("")
    );
    assert!(!host.has_attribute("data-telar-document-scroll"));
}

#[wasm_bindgen_test]
async fn a_page_the_reader_scrolled_with_nothing_focused_stays_where_they_left_it() {
    let commands = long_page();
    serve(&commands, CLEAR);
    if let Some(active) = document().active_element() {
        let _ = active
            .dyn_into::<web_sys::HtmlElement>()
            .map(|active| active.blur());
    }
    window().scroll_to_with_x_and_y(0.0, 900.0);
    next_frames().await;

    take_over(&commands, CLEAR);
    next_frames().await;

    assert_eq!(window().scroll_y().unwrap_or_default(), 900.0);
}
