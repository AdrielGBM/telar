//! What a sticky box covers in a live document: the siblings beside it whatever their order, as a target that draws the frame paints it over them, and nothing outside its parent, so a box sticking inside a later sibling stays under the one its parent stands beside.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test` — see the crate README.

#![cfg(target_arch = "wasm32")]

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::Event;
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{ComponentList, LayoutItem, NodeId, StyledContainer, WindowRoot, box_item};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const SURFACE: Size = Size::new(400.0, 300.0);

fn block(style: LayoutStyle, held: Vec<Box<dyn LayoutItem>>) -> (StyledContainer, NodeId) {
    let blue = |_| RectStyle::filled(Color::from_rgb_u8(30, 90, 200), 0.0);
    let block = StyledContainer::new(style, blue, held).expect("the block builds");
    let node = block.layout_node();
    (block, node)
}

/// Draws `page` at the top left of the browser's view, and keeps it there for as long as what it returns is held.
fn shown(page: StyledContainer) -> (ComponentList, DomRenderer) {
    let document = web_sys::window().unwrap().document().unwrap();
    let body = document.body().unwrap();
    body.style().set_property("margin", "0").unwrap();
    let host: web_sys::HtmlElement = document
        .create_element("div")
        .unwrap()
        .dyn_into()
        .expect("a div is an HTML element");
    body.insert_before(&host, body.first_child().as_ref())
        .unwrap();
    let mut tree = ComponentList::new(WindowRoot::new(box_item(page)));
    tree.on_event(&Event::WindowResized {
        width: SURFACE.width as u32,
        height: SURFACE.height as u32,
    });
    ui_core::relayout_if_dirty();
    let mut renderer = DomRenderer::new(host).expect("a renderer on the host");
    renderer
        .render_frame(&tree.commands().clone(), None)
        .expect("the frame reconciled");
    (tree, renderer)
}

fn box_at(x: f32, y: f32) -> Option<u64> {
    let document = web_sys::window()?.document()?;
    let hit = document.element_from_point(x, y)?;
    hit.closest(&format!("[{ID_ATTRIBUTE}]"))
        .ok()??
        .get_attribute(ID_ATTRIBUTE)?
        .parse()
        .ok()
}

#[wasm_bindgen_test]
fn a_sticky_box_covers_its_later_siblings_and_the_boxes_sticking_inside_them() {
    ui_core::init_surface_text_metrics(std::sync::Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(SURFACE);

    let sized =
        |width: f32, height: f32| LayoutStyle::new().width(width).height(height).shrink(0.0);
    let (header, header_node) = block(sized(300.0, 40.0).sticky().inset_top(0.0), vec![]);
    let (pinned, pinned_node) = block(sized(100.0, 60.0).sticky().inset_start(0.0), vec![]);
    let (passing, passing_node) = block(sized(100.0, 60.0).margin_start(-50.0), vec![]);
    let line = sized(300.0, 60.0).flex_row().margin_top(-20.0);
    let (row, _) = block(line, vec![box_item(pinned), box_item(passing)]);
    let column = sized(300.0, 200.0).flex_column();
    let (page, _) = block(column, vec![box_item(header), box_item(row)]);
    let _shown = shown(page);

    let [header, pinned, passing] = [header_node, pinned_node, passing_node].map(u64::from);
    assert_eq!(box_at(20.0, 60.0), Some(pinned));
    assert_eq!(box_at(130.0, 60.0), Some(passing));
    assert_eq!(
        box_at(75.0, 60.0),
        Some(pinned),
        "the cell written after a sticky one passes under it"
    );
    assert_eq!(
        box_at(130.0, 30.0),
        Some(header),
        "a row written after a sticky header passes under it"
    );
    assert_eq!(
        box_at(20.0, 30.0),
        Some(header),
        "and so does the cell that sticks inside that row"
    );
}
