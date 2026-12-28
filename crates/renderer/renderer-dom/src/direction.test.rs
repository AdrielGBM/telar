//! The direction the surface reads in, set while the page is shown, as the document lays it out: a row starts at the right edge right to left whatever `<html dir>` says.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test` — see the crate README.

#![cfg(target_arch = "wasm32")]

use geometry_core::Size;
use i18n_core::Direction;
use layout_core::LayoutStyle;
use platform_core::Event;
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, NodeId, StyledContainer, WindowRoot, box_item,
    set_direction,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const WIDTH: f32 = 400.0;
const ITEM: f32 = 100.0;

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

#[wasm_bindgen_test]
fn a_row_starts_at_the_right_edge_once_the_surface_reads_right_to_left() {
    ui_core::init_surface_text_metrics(std::sync::Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(WIDTH, 100.0));
    set_direction(Direction::Ltr);
    let items: Vec<Box<dyn LayoutItem>> = (0..2u8)
        .map(|at| {
            let fill = Color::from_rgb_u8(80 * at, 90, 200);
            box_item(
                StyledContainer::new(
                    LayoutStyle::new().width(ITEM).height(40.0),
                    move |_| RectStyle::filled(fill, 0.0),
                    vec![],
                )
                .expect("an item builds"),
            )
        })
        .collect();
    let first: NodeId = items[0].layout_node();
    let row =
        Container::new(LayoutStyle::new().flex_row().width(WIDTH), items).expect("the row builds");
    let mut tree = ComponentList::new(WindowRoot::new(box_item(row)));
    tree.on_event(&Event::WindowResized {
        width: WIDTH as u32,
        height: 100,
    });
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
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let mut render = || {
        ui_core::relayout_if_dirty();
        let frame = tree.commands().clone();
        renderer
            .render_frame(&frame, None)
            .expect("the frame reconciled");
    };
    let id: u64 = first.into();
    let start_of_first = |host: &web_sys::HtmlElement| {
        let item = host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
            .ok()
            .flatten()
            .expect("the first item is in the document")
            .get_bounding_client_rect();
        let at = host.get_bounding_client_rect();
        (item.left() - at.left(), item.right() - at.left())
    };
    render();
    assert_eq!(
        start_of_first(&host).0,
        0.0,
        "left to right it starts at the left"
    );

    set_direction(Direction::Rtl);
    render();
    let shown = start_of_first(&host);
    host.remove();
    set_direction(Direction::Ltr);
    assert_eq!(
        shown.1, WIDTH as f64,
        "right to left the document lays the row out from the right edge, as the kernel does"
    );
}
