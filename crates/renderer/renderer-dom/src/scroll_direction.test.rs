//! A row the document scrolls sideways, whose writing direction flips while it is shown: the document's own scroll stays as far from the row's start as it was, the right edge once it reads right to left.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test` — see the crate README.

#![cfg(target_arch = "wasm32")]

use geometry_core::Size;
use i18n_core::Direction;
use layout_core::LayoutStyle;
use platform_core::Event;
use renderer_core::{Color, ElementId, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, LayoutScrollArea, NodeId, ScrollViewport,
    StyledContainer, WindowRoot, box_item, set_direction,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const VIEW: f32 = 300.0;
const ITEM: f32 = 100.0;

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn host() -> web_sys::HtmlElement {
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

/// Reads the page in `direction`, as a locale does on the web: the document root says it and the layout follows.
fn read_in(direction: Direction) {
    let root = document().document_element().expect("a root element");
    let _ = root.set_attribute("dir", direction.as_str());
    set_direction(direction);
}

struct Page {
    host: web_sys::HtmlElement,
    tree: ComponentList,
    renderer: DomRenderer,
    viewport: ScrollViewport,
    items: Vec<NodeId>,
}

impl Page {
    /// A row of five items, each [`ITEM`] wide, in a scroll [`VIEW`] wide, read left to right.
    fn row() -> Self {
        ui_core::init_surface_text_metrics(std::sync::Arc::new(CanvasTextMetrics));
        ui_core::set_surface_conventions(
            platform_core::SurfaceConventions::default().as_document(),
        );
        ui_core::set_surface_size(Size::new(VIEW, 100.0));
        read_in(Direction::Ltr);
        let items: Vec<Box<dyn LayoutItem>> = (0..5u8)
            .map(|at| {
                let fill = Color::from_rgb_u8(40 * at, 90, 200);
                box_item(
                    StyledContainer::new(
                        LayoutStyle::new().width(ITEM).height(40.0).shrink(0.0),
                        move |_| RectStyle::filled(fill, 0.0),
                        vec![],
                    )
                    .expect("an item builds"),
                )
            })
            .collect();
        let nodes = items.iter().map(|item| item.layout_node()).collect();
        let mut handed = None;
        let area =
            LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(40.0), |viewport| {
                handed = Some(viewport);
                Ok(box_item(Container::new(
                    LayoutStyle::new().flex_row(),
                    items,
                )?))
            })
            .expect("the scroll builds");
        let mut tree = ComponentList::new(WindowRoot::new(box_item(area)));
        tree.on_event(&Event::WindowResized {
            width: VIEW as u32,
            height: 100,
        });
        let host = host();
        let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
        let mut page = Self {
            host,
            tree,
            renderer,
            viewport: handed.expect("the scroll hands out its viewport"),
            items: nodes,
        };
        page.render();
        page
    }

    fn render(&mut self) {
        ui_core::relayout_if_dirty();
        let frame = self.tree.commands().clone();
        self.renderer
            .render_frame(&frame, None)
            .expect("the frame reconciled");
    }

    fn element_of(&self, node: NodeId) -> web_sys::Element {
        let id: u64 = node.into();
        self.host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
            .ok()
            .flatten()
            .unwrap_or_else(|| panic!("box {id} is in the document"))
    }

    fn scroller(&self) -> web_sys::Element {
        self.element_of(self.viewport.area())
    }

    /// The document scrolled the row to `x`, and says so, as its scroll event does.
    fn scrolled_to(&mut self, x: f32) {
        self.scroller().set_scroll_left(x as i32);
        self.tree.on_event(&Event::BoxScrolled {
            box_id: ElementId(self.viewport.area().into()),
            x,
            y: 0.0,
        });
        self.render();
    }

    /// How far the item at `index` stands in from the edge the row starts at, read in `direction`.
    fn inset_from_start(&self, index: usize, direction: Direction) -> f64 {
        let view = self.scroller().get_bounding_client_rect();
        let item = self
            .element_of(self.items[index])
            .get_bounding_client_rect();
        match direction {
            Direction::Ltr => item.left() - view.left(),
            Direction::Rtl => view.right() - item.right(),
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.host.remove();
        read_in(Direction::Ltr);
    }
}

#[wasm_bindgen_test]
fn a_row_scrolled_one_item_in_stays_one_item_from_its_start_as_it_turns_right_to_left() {
    let mut page = Page::row();
    page.scrolled_to(ITEM);
    assert_eq!(
        page.inset_from_start(1, Direction::Ltr),
        0.0,
        "scrolled one item in"
    );

    read_in(Direction::Rtl);
    page.render();
    assert_eq!(
        page.scroller().scroll_left(),
        -(ITEM as i32),
        "the document's scroll counts from the start, below zero right to left"
    );
    assert_eq!(
        page.inset_from_start(1, Direction::Rtl),
        0.0,
        "the same item stands at the right edge, where the row now starts"
    );
}

#[wasm_bindgen_test]
fn a_row_at_its_start_stays_at_its_start_as_it_turns_right_to_left() {
    let mut page = Page::row();
    read_in(Direction::Rtl);
    page.render();
    assert_eq!(page.scroller().scroll_left(), 0);
    assert_eq!(page.inset_from_start(0, Direction::Rtl), 0.0);
}
