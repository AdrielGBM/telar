//! The wheel over a layer drawn over the page, in a document: what scrolls inside the layer keeps its turns, and every other one over its boxes is kept from the page behind.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`: see the crate README.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::Event;
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    CloseRequest, ComponentList, Container, LayoutItem, LayoutScrollArea, Modality, NodeId,
    Overlay, PressAway, StyledContainer, WindowRoot, box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const SURFACE: (f32, f32) = (400.0, 300.0);

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn block(height: f32) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(200.0).height(height).shrink(0.0),
        |_| RectStyle::filled(Color::from_rgb_u8(40, 90, 200), 0.0),
        vec![],
    )
    .expect("the block builds")
}

/// A page behind an open layer holding a plain block over a pane that scrolls.
struct Page {
    host: web_sys::HtmlElement,
    behind: NodeId,
    plain: NodeId,
    scrolled: NodeId,
    _tree: ComponentList,
    _built: ui_core::OwnedBuild,
    _renderer: DomRenderer,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.host.remove();
    }
}

fn page(modality: Modality) -> Page {
    ui_core::reset_layout_runtime();
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(SURFACE.0, SURFACE.1));
    let (behind, plain, held) = (block(100.0), block(50.0), block(400.0));
    let nodes = [&behind, &plain, &held].map(|block| block.layout_node());
    let (mut tree, built) = ui_core::OwnedBuild::run(move || {
        let pane =
            LayoutScrollArea::new(LayoutStyle::new().width(200.0).height(80.0), box_item(held))
                .expect("the pane builds");
        let layer = Overlay::dismissable(
            LayoutStyle::new().flex_column(),
            |_: CloseRequest| {},
            modality,
            PressAway::Holds,
            || Ok(vec![box_item(plain), box_item(pane)]),
        )
        .expect("the layer builds");
        let column = Container::new(
            LayoutStyle::new().flex_column(),
            vec![box_item(behind), box_item(layer)],
        )
        .expect("the page builds");
        ComponentList::new(WindowRoot::new(box_item(column)))
    });
    tree.on_event(&Event::WindowResized {
        width: SURFACE.0 as u32,
        height: SURFACE.1 as u32,
    });
    ui_core::relayout_if_dirty();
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
    renderer
        .render_frame(&tree.commands().clone(), None)
        .expect("the frame reconciled");
    let [behind, plain, scrolled] = nodes;
    Page {
        host,
        behind,
        plain,
        scrolled,
        _tree: tree,
        _built: built,
        _renderer: renderer,
    }
}

/// Turns the wheel down over the box of `node`, with Ctrl held or not, and says whether the browser was left to scroll by it.
fn turn(page: &Page, node: NodeId, ctrl: bool) -> bool {
    let init = web_sys::WheelEventInit::new();
    init.set_delta_y(60.0);
    init.set_ctrl_key(ctrl);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event =
        web_sys::WheelEvent::new_with_event_init_dict("wheel", &init).expect("a wheel event");
    let id: u64 = node.into();
    page.host
        .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
        .expect("a valid selector")
        .expect("the box is in the document")
        .dispatch_event(&event)
        .expect("the wheel was sent");
    !event.default_prevented()
}

#[wasm_bindgen_test]
fn a_modal_layer_keeps_the_wheel_from_the_page_and_leaves_it_to_what_scrolls_inside() {
    let page = page(Modality::Modal);
    assert!(
        !turn(&page, page.plain, false),
        "nothing under the pointer scrolls, so nothing does"
    );
    assert!(turn(&page, page.scrolled, false), "the pane takes its turn");
}

#[wasm_bindgen_test]
fn a_wheel_that_zooms_is_the_browser_s_over_a_modal_layer_too() {
    let page = page(Modality::Modal);
    assert!(turn(&page, page.plain, true));
}

#[wasm_bindgen_test]
fn a_modeless_layer_keeps_the_wheel_over_its_own_boxes_and_leaves_the_rest_to_the_page() {
    let page = page(Modality::Modeless);
    assert!(
        !turn(&page, page.plain, false),
        "nothing under the pointer scrolls, so nothing does"
    );
    assert!(turn(&page, page.scrolled, false), "the pane takes its turn");
    assert!(turn(&page, page.behind, false));
}
