//! A person's selection in a document whose rows are only built around the view: the rows it ends in stay, and the browser's copy takes every row between them. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Size;
use layout_core::{LayoutError, LayoutStyle};
use platform_core::{Delivery, Destination, Event, EventHandler, Platform, Uri, WindowConfig};
use platform_web::{PageNames, WebClipboard, WebPlatform, WebPlatformConfig, WebWindow};
use renderer_core::{Color, Declared, RenderBackend, TextStyle};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, LayoutScrollArea, ScrollViewport, Selectable, Text,
    TextRun, VirtualList, VirtualRows, WindowRoot, box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const ROW: f32 = 20.0;
const COUNT: usize = 1000;

thread_local! {
    static VIEWPORT: RefCell<Option<ScrollViewport>> = const { RefCell::new(None) };
    static HOST: RefCell<Option<web_sys::HtmlElement>> = const { RefCell::new(None) };
}

/// An app of numbered lines in a scroll, drawn as a document as a page draws one.
struct App {
    tree: ComponentList,
    renderer: DomRenderer,
}

impl EventHandler<WebWindow> for App {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        if ui_core::follow_box_event(&event, |_| {}).is_none() {
            reactive_core::batch(|| self.tree.on_event(&event));
        }
    }

    fn on_redraw(&mut self, _window: &WebWindow) {
        ui_core::relayout_if_dirty();
        self.renderer
            .render_frame(&self.tree.commands(), None)
            .expect("the frame reconciled");
    }
}

fn line(at: usize) -> String {
    format!("Line {at}")
}

fn lines(places: impl IntoIterator<Item = usize>) -> String {
    places.into_iter().map(line).collect::<Vec<_>>().join("\n")
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// Words after the rows, some of them strong and in a link.
fn closing() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let to_the_guide = |words: &'static str| {
        TextRun::new(move || words.to_string()).to(|| {
            Uri::parse("https://example.com")
                .map(Destination::External)
                .ok()
        })
    };
    let strong = || Declared::default().with_font_weight(700);
    let runs = vec![
        TextRun::new(|| "See ".to_string()),
        to_the_guide("the "),
        to_the_guide("guide").declaring(strong),
    ];
    Ok(box_item(Text::runs(runs, LayoutStyle::new(), |_| {
        TextStyle::new(12.0, Color::BLACK)
    })?))
}

/// The page's one app, mounted by whichever test asks first, with nothing selected in it.
fn app() -> web_sys::HtmlElement {
    let _ = selection().remove_all_ranges();
    if let Some(host) = HOST.with(|host| host.borrow().clone()) {
        return host;
    }
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    let _ = host.set_attribute("style", "width:300px;height:200px");
    let body = document().body().expect("a body");
    body.append_child(&host).expect("the host is in the page");
    services_core::set_clipboard(Arc::new(WebClipboard));
    ui_core::reset_layout_runtime();
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(300.0, 200.0));
    let built = LayoutScrollArea::new_with(LayoutStyle::new().width(300.0).height(200.0), |view| {
        VIEWPORT.with(|kept| *kept.borrow_mut() = Some(view.clone()));
        let rows = VirtualRows::fixed(view, ROW);
        rows.copies(|| (0..COUNT).map(|at| (at, line(at))).collect());
        let list = VirtualList::new(
            LayoutStyle::column(),
            rows,
            0.0,
            || (0..COUNT).collect(),
            |at: &usize| *at,
            |_, at| {
                let style = LayoutStyle::new().height(ROW).shrink(0.0);
                let ink = || TextStyle::new(12.0, Color::BLACK);
                Ok(box_item(Text::new(move || line(at.get()), style, ink)?))
            },
        )?;
        let content = Container::new(LayoutStyle::column(), vec![box_item(list), closing()?])?;
        Ok(box_item(content))
    });
    let page = built.expect("the page builds").selectable(|| true);
    let app = App {
        tree: ComponentList::new(WindowRoot::new(box_item(page))),
        renderer: DomRenderer::new(host.clone()).expect("a renderer on the host"),
    };
    let config = WebPlatformConfig {
        host: None,
        autofocus: false,
        owns_gestures: true,
        holds_finger: || false,
        owns_scroll: true,
        owns_context_menu: false,
        owns_keyboard: false,
        delivery: Delivery::Document,
        location: None,
        page: PageNames::default(),
    };
    WebPlatform::with_host(host.clone(), config)
        .run(WindowConfig::default(), app)
        .expect("the platform mounted");
    HOST.with(|kept| *kept.borrow_mut() = Some(host.clone()));
    host
}

/// The browser's selection events and the app's frames after them.
async fn next_frames() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .expect("a window")
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 120);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

async fn scroll_to(row: usize) {
    VIEWPORT.with(|kept| {
        let view = kept.borrow();
        let view = view.as_ref().expect("the app is mounted");
        view.scroll_to(0.0, row as f32 * ROW);
    });
    platform_core::loop_waker().expect("the platform's own")();
    next_frames().await;
}

fn selection() -> web_sys::Selection {
    let window = web_sys::window().expect("a window");
    let selection = window.get_selection().expect("a readable selection");
    selection.expect("the page has a selection")
}

/// The text node of the line at `at`, while the document holds it.
fn words_of(host: &web_sys::HtmlElement, at: usize) -> Option<web_sys::Node> {
    let boxes = host
        .query_selector_all(&format!("[{ID_ATTRIBUTE}]"))
        .expect("a valid selector");
    let mut words = (0..boxes.length()).filter_map(|index| boxes.item(index)?.first_child());
    words.find(|words| {
        words.node_type() == web_sys::Node::TEXT_NODE && words.node_value() == Some(line(at))
    })
}

/// What a copy put on the clipboard, in plain text and in HTML.
#[derive(Debug, PartialEq)]
struct Copied {
    plain: String,
    html: String,
}

impl Copied {
    fn lines(places: impl IntoIterator<Item = usize>) -> Self {
        let places: Vec<usize> = places.into_iter().collect();
        let html = places.iter().map(|&at| format!("<p>{}</p>", line(at)));
        Self {
            html: html.collect(),
            plain: lines(places),
        }
    }
}

/// What a copy the browser makes puts on the clipboard, read as the last listener on the page does, or `None` where it is left to copy what it selected.
fn copied(host: &web_sys::HtmlElement) -> Option<Copied> {
    let carries = web_sys::DataTransfer::new().expect("a transfer");
    let init = web_sys::ClipboardEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    init.set_clipboard_data(Some(&carries));
    let event = web_sys::ClipboardEvent::new_with_event_init_dict("copy", &init).expect("a copy");
    let heard = Rc::new(RefCell::new(None));
    let hears = {
        let heard = Rc::clone(&heard);
        Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |event: web_sys::ClipboardEvent| {
            let carries = event
                .clipboard_data()
                .expect("a copy carries what it copies");
            let read = |kind: &str| carries.get_data(kind).expect("readable data");
            *heard.borrow_mut() = event.default_prevented().then(|| Copied {
                plain: read("text/plain"),
                html: read("text/html"),
            });
        })
    };
    let window = web_sys::window().expect("a window");
    let listener = hears.as_ref().unchecked_ref();
    window
        .add_event_listener_with_callback("copy", listener)
        .expect("listening");
    host.dispatch_event(&event).expect("dispatched");
    window
        .remove_event_listener_with_callback("copy", listener)
        .expect("no longer listening");
    heard.take()
}

#[wasm_bindgen_test]
async fn a_selection_stretched_past_the_rows_built_copies_every_row_between() {
    let host = app();
    scroll_to(0).await;
    let first = words_of(&host, 3).expect("the line is on screen");
    selection()
        .set_base_and_extent(&first, 0, &first, 4)
        .expect("a word is selected");
    next_frames().await;
    let word = "Line".to_owned();
    let word = Copied {
        plain: word.clone(),
        html: word,
    };
    assert_eq!(copied(&host), Some(word), "a word is no paragraph");

    scroll_to(900).await;
    assert!(words_of(&host, 20).is_none(), "rows scrolled away are gone");
    assert!(words_of(&host, 3).is_some(), "but the one it starts in");
    let last = words_of(&host, 900).expect("the line is on screen");
    selection()
        .extend_with_offset(&last, line(900).len() as u32)
        .expect("the selection is stretched");
    next_frames().await;

    assert_eq!(copied(&host), Some(Copied::lines(3..=900)));
}

#[wasm_bindgen_test]
async fn everything_selected_copies_every_row_and_what_the_words_after_them_are() {
    let host = app();
    scroll_to(400).await;
    selection()
        .select_all_children(&host)
        .expect("all of the app is selected");
    next_frames().await;

    let rows = Copied::lines(0..COUNT);
    let all = Copied {
        plain: rows.plain + "\nSee the guide",
        html: rows.html
            + "<p>See <a href=\"https://example.com\">the <strong>guide</strong></a></p>",
    };
    assert_eq!(copied(&host), Some(all));
}

#[wasm_bindgen_test]
async fn a_selection_that_takes_text_beside_the_app_is_the_browsers_to_copy() {
    let host = app();
    scroll_to(0).await;
    let beside = document().create_element("p").expect("a paragraph");
    beside.set_text_content(Some("Beside the app"));
    let body = document().body().expect("a body");
    body.append_child(&beside)
        .expect("the paragraph is in the page");
    let first = words_of(&host, 3).expect("the line is on screen");
    selection()
        .set_base_and_extent(&first, 0, &beside, 1)
        .expect("both are selected");
    next_frames().await;

    let copied = copied(&host);
    beside.remove();

    assert_eq!(copied, None);
}

#[wasm_bindgen_test]
async fn nothing_selected_leaves_the_copy_to_the_browser() {
    let host = app();
    next_frames().await;

    assert_eq!(copied(&host), None);
}
