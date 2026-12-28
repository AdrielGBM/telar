//! A page opened at an address naming an anchor, built by the app rather than served: the first frame creates the elements, and the reader ends up at the anchor anyway.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test` — see the crate README.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::sync::Arc;

use layout_core::{LayoutStyle, SizeDimension};
use platform_core::Location;
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, LayoutScrollArea, NodeId, PageAnchor, ScrollPage,
    StyledContainer, box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

struct Shown {
    _tree: ComponentList,
    _renderer: DomRenderer,
    host: web_sys::HtmlElement,
}

fn window() -> web_sys::Window {
    web_sys::window().expect("a window")
}

fn document() -> web_sys::Document {
    window().document().expect("a document")
}

fn panel(height: f32, red: u8) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(height),
        move |_| RectStyle::filled(Color::from_rgb_u8(red, 90, 200), 0.0),
        vec![],
    )
    .expect("the panel builds")
}

fn column(children: Vec<Box<dyn LayoutItem>>) -> Container {
    Container::new(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        children,
    )
    .expect("the column builds")
}

fn view() -> (f32, f32) {
    let root = document().document_element().expect("a root element");
    (root.client_width() as f32, root.client_height() as f32)
}

fn open_at(anchor: &str) {
    SHOWN.with(|shown| {
        if let Some(previous) = shown.borrow_mut().take() {
            previous.host.remove();
        }
    });
    window().scroll_to_with_x_and_y(0.0, 0.0);
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    platform_core::receive_location_history(vec![Location::default().with_fragment(anchor)]);
}

/// Lays `content` out as a scrolling page and draws its first frame, and no other: nothing on an idle page asks for a second.
fn show(content: Container) {
    let (width, height) = view();
    ui_core::set_surface_size(geometry_core::Size::new(width, height));
    let mut page = ScrollPage::new(Box::new(content)).expect("the page builds");
    page.relayout(width, height);
    let tree = ComponentList::new(page);
    ui_core::relayout_if_dirty();

    let body = document().body().expect("a body");
    let _ = body.style().set_property("margin", "0");
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    let _ = host.style().set_property("width", "100%");
    let _ = host.style().set_property("height", "100vh");
    body.insert_before(host.as_ref(), body.first_child().as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    renderer
        .render_frame(&tree.commands().clone(), None)
        .expect("the frame reconciled");
    SHOWN.with(|shown| {
        *shown.borrow_mut() = Some(Shown {
            _tree: tree,
            _renderer: renderer,
            host,
        })
    });
}

fn top_of(node: NodeId) -> f64 {
    let id: u64 = node.into();
    document()
        .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
        .ok()
        .flatten()
        .unwrap_or_else(|| panic!("box {id} is in the document"))
        .get_bounding_client_rect()
        .top()
}

fn assert_at_the_top(node: NodeId) {
    let top = top_of(node);
    assert!(
        top.abs() < 1.0,
        "the anchor is at the top of the view, at {top}"
    );
}

#[wasm_bindgen_test]
fn an_anchor_the_address_names_is_reached_by_the_first_frame_of_a_page_the_document_scrolls() {
    const ANCHOR: &str = "below-the-fold";
    open_at(ANCHOR);
    let height = view().1;
    let target = panel(120.0, 60).page_anchor(|| ANCHOR);
    let target_node = target.layout_node();

    show(column(vec![
        box_item(panel(height * 2.0, 120)),
        box_item(target),
        box_item(panel(height * 2.0, 160)),
    ]));

    assert_at_the_top(target_node);
}

#[wasm_bindgen_test]
fn an_anchor_inside_a_scroll_area_of_the_page_is_reached_by_the_first_frame() {
    const ANCHOR: &str = "inside-a-scroll";
    open_at(ANCHOR);
    let height = view().1;
    let target = panel(40.0, 60).page_anchor(|| ANCHOR);
    let target_node = target.layout_node();
    let inner = column(vec![
        box_item(panel(400.0, 100)),
        box_item(target),
        box_item(panel(400.0, 100)),
    ]);
    let area = LayoutScrollArea::new(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(200.0),
        Box::new(inner),
    )
    .expect("the scroll area builds");

    show(column(vec![
        box_item(panel(height * 2.0, 120)),
        box_item(area),
        box_item(panel(height * 2.0, 160)),
    ]));

    assert_at_the_top(target_node);
}
