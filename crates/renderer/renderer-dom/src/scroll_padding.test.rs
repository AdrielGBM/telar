//! The padding of a scroll in a document: the browser puts what the scroll holds where layout does, inside the padding on every edge, scrolled to either end and in both directions, and sticks a box inside it.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`: see the crate README.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::{Rect, Size};
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, LayoutScrollArea, NodeId, ScrollViewport,
    StyledContainer, box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const VIEW: Size = Size {
    width: 300.0,
    height: 200.0,
};

fn padded() -> LayoutStyle {
    LayoutStyle::new()
        .width(VIEW.width)
        .height(VIEW.height)
        .pad_top(11.0)
        .pad_bottom(23.0)
        .pad_start(31.0)
        .pad_end(47.0)
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// A scroll shown in a document, the viewport it handed over and the boxes to look at.
struct Shown {
    host: web_sys::HtmlElement,
    tree: ComponentList,
    renderer: DomRenderer,
    viewport: ScrollViewport,
    watched: Vec<NodeId>,
    _built: ui_core::OwnedBuild,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.host.remove();
        ui_core::set_direction(Direction::Ltr);
    }
}

fn block(style: LayoutStyle) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            style.shrink(0.0),
            |_| RectStyle::filled(Color::from_rgb_u8(40, 90, 200), 0.0),
            vec![],
        )
        .expect("the box builds"),
    )
}

fn shown(direction: Direction, held: LayoutStyle, boxes: Vec<LayoutStyle>) -> Shown {
    ui_core::reset_layout_runtime();
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(VIEW);
    ui_core::set_direction(direction);
    let ((tree, viewport, watched), built) = ui_core::OwnedBuild::run(move || {
        let boxes: Vec<Box<dyn LayoutItem>> = boxes.into_iter().map(block).collect();
        let watched: Vec<NodeId> = boxes.iter().map(|item| item.layout_node()).collect();
        let content = Container::new(held, boxes).expect("the content builds");
        let mut viewport = None;
        let area = LayoutScrollArea::new_with(padded(), |handed| {
            viewport = Some(handed);
            Ok(box_item(content))
        })
        .expect("the scroll builds");
        ui_core::compute_layout(
            area.layout_node(),
            AvailableSpace::Definite(VIEW.width),
            AvailableSpace::Definite(VIEW.height),
        )
        .expect("the scroll lays out");
        let viewport = viewport.expect("the scroll handed its viewport over");
        (ComponentList::new(area), viewport, watched)
    });
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    host.set_attribute("dir", direction.as_str())
        .expect("the host takes the surface's direction");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let mut shown = Shown {
        host,
        tree,
        renderer,
        viewport,
        watched,
        _built: built,
    };
    shown.render();
    shown
}

impl Shown {
    fn render(&mut self) {
        ui_core::relayout_if_dirty();
        let frame = self.tree.commands().clone();
        self.renderer
            .render_frame(&frame, None)
            .expect("the frame reconciled");
    }

    fn element(&self, node: NodeId) -> web_sys::Element {
        self.host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{}\"]", u64::from(node)))
            .expect("a valid selector")
            .expect("the box is in the document")
    }

    /// Where the document shows `node`, from the corner of the scroll.
    fn in_document(&self, node: NodeId) -> Rect {
        let scroll = self
            .element(self.viewport.area())
            .get_bounding_client_rect();
        let at = self.element(node).get_bounding_client_rect();
        Rect::new(
            (at.x() - scroll.x()) as f32,
            (at.y() - scroll.y()) as f32,
            at.width() as f32,
            at.height() as f32,
        )
    }

    /// Scrolls to `(x, y)`, and holds the document to where layout puts every box there.
    fn agrees_at(&mut self, x: f32, y: f32) {
        self.viewport.scroll_to(x, y);
        self.render();
        let scroller = self.element(self.viewport.area());
        assert_eq!(
            (scroller.scroll_left() as f32, scroller.scroll_top() as f32),
            self.viewport.peek_offset(),
            "the document goes as far as layout says there is to go"
        );
        for &node in &self.watched {
            let laid_out = ui_core::visible_rect(node).expect("the box is laid out");
            let shown = self.in_document(node);
            assert_eq!(shown, laid_out, "scrolled to ({x}, {y})");
        }
    }

    /// The offsets that show the start and the end of all there is to scroll, as the document counts them.
    fn ends(&self) -> [(f32, f32); 2] {
        let scroller = self.element(self.viewport.area());
        let across = (scroller.scroll_width() - scroller.client_width()) as f32;
        let down = (scroller.scroll_height() - scroller.client_height()) as f32;
        let sign = match ui_core::use_direction() {
            Direction::Ltr => 1.0,
            Direction::Rtl => -1.0,
        };
        [(0.0, 0.0), (across * sign, down)]
    }
}

fn boxes(size: (f32, f32)) -> Vec<LayoutStyle> {
    (0..6)
        .map(|_| LayoutStyle::new().width(size.0).height(size.1))
        .collect()
}

#[wasm_bindgen_test]
fn a_column_stands_inside_the_padding_from_its_start_to_its_end() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let column = LayoutStyle::new().flex_column();
        let mut shown = shown(direction, column, boxes((100.0, 90.0)));
        assert_eq!(
            shown.ends()[1],
            (0.0, 11.0 + 6.0 * 90.0 + 23.0 - VIEW.height)
        );
        for (x, y) in shown.ends() {
            shown.agrees_at(x, y);
        }
    }
}

#[wasm_bindgen_test]
fn a_row_that_runs_past_its_scroll_ends_inside_the_padding() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let row = LayoutStyle::new().flex_row();
        let mut shown = shown(direction, row, boxes((100.0, 90.0)));
        let across = 31.0 + 6.0 * 100.0 + 47.0 - VIEW.width;
        assert_eq!(shown.ends()[1].0.abs(), across, "{direction:?}");
        for (x, y) in shown.ends() {
            shown.agrees_at(x, y);
        }
    }
}

#[wasm_bindgen_test]
fn a_row_with_a_padding_of_its_own_keeps_it_at_its_end() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let row = LayoutStyle::new().flex_row().pad(13.0);
        let mut shown = shown(direction, row, boxes((100.0, 90.0)));
        let across = 31.0 + 13.0 + 6.0 * 100.0 + 13.0 + 47.0 - VIEW.width;
        assert_eq!(shown.ends()[1].0.abs(), across, "{direction:?}");
        for (x, y) in shown.ends() {
            shown.agrees_at(x, y);
        }
    }
}

#[wasm_bindgen_test]
fn a_box_sticks_inside_the_padding() {
    let bar = LayoutStyle::new().sticky().inset_top(0.0).height(30.0);
    let rest = LayoutStyle::new().height(900.0);
    let column = LayoutStyle::new().flex_column();
    let mut shown = shown(Direction::Ltr, column, vec![bar, rest]);
    shown.agrees_at(0.0, 0.0);
    shown.agrees_at(0.0, 400.0);
    assert_eq!(shown.in_document(shown.watched[0]).y, 11.0);
}
