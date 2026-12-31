//! Where the browser draws the bands of a focus ring that stand inside a control's edge, for controls away from the corner of what they are in: on the page, in a dialog and around a box that scrolls. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::Event;
use renderer_core::{ElementId, RectStyle, RenderBackend, Role};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, LayoutScrollArea, NodeId, Overlay, StyledContainer,
    WindowRoot, box_item, focus,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const WIDTH: f32 = 400.0;
const HEIGHT: f32 = 300.0;

fn start() {
    if ui_core::surface_text_metrics().is_none() {
        ui_core::init_surface_text_metrics(std::sync::Arc::new(CanvasTextMetrics));
    }
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(WIDTH, HEIGHT));
}

fn button() -> StyledContainer {
    let style = LayoutStyle::new().width(120.0).height(40.0);
    StyledContainer::new(style, |_| RectStyle::default(), vec![])
        .expect("the button builds")
        .on_press(|_| ())
        .stop(Role::Button)
}

/// `item` well away from the corner of the box it is in.
fn set_in(item: impl LayoutItem + 'static) -> Box<dyn LayoutItem> {
    let style = LayoutStyle::new()
        .flex_column()
        .pad_left(90.0)
        .pad_top(70.0);
    box_item(Container::new(style, vec![box_item(item)]).expect("the box builds"))
}

fn host() -> web_sys::HtmlElement {
    let document = web_sys::window().and_then(|window| window.document());
    let document = document.expect("a document");
    let host = document.create_element("div").expect("a host element");
    let body = document.body().expect("a body");
    body.append_child(&host)
        .expect("the host went into the page");
    host.dyn_into().expect("a div is an HTML element")
}

struct Page {
    host: web_sys::HtmlElement,
    tree: ComponentList,
    renderer: DomRenderer,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.host.remove();
    }
}

impl Page {
    /// `item` drawn with the keyboard on its first stop.
    fn holding(item: Box<dyn LayoutItem>) -> Self {
        let mut tree = ComponentList::new(WindowRoot::new(item));
        let (width, height) = (WIDTH as u32, HEIGHT as u32);
        tree.on_event(&Event::WindowResized { width, height });
        ui_core::relayout_if_dirty();
        focus::focus_next();
        let host = host();
        let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
        let mut page = Self {
            host,
            tree,
            renderer,
        };
        page.draw();
        page
    }

    fn draw(&mut self) {
        let frame = self.tree.commands().clone();
        let drawn = self.renderer.render_frame(&frame, None);
        drawn.expect("the frame reconciled");
    }

    fn element(&self, node: NodeId) -> web_sys::Element {
        let named = format!("[{ID_ATTRIBUTE}=\"{}\"]", u64::from(node));
        let found = self.host.query_selector(&named).expect("a valid selector");
        found.expect("the box is in the document")
    }

    /// Holds every band drawn inside `control` to stand as far in from each of its edges. A scroll's bars are drawn beside them, and are no frame.
    fn assert_ringed_inside(&self, control: NodeId) {
        let control = self.element(control);
        let bounds = control.get_bounding_client_rect();
        assert!(bounds.left() > 60.0 && bounds.top() > 60.0, "set in");
        let children = control.children();
        let bands: Vec<_> = (0..children.length())
            .filter_map(|at| children.item(at))
            .filter(|child| !child.has_attribute(ID_ATTRIBUTE))
            .map(|band| band.get_bounding_client_rect())
            .filter(|band| {
                band.width() > bounds.width() / 2.0 && band.height() > bounds.height() / 2.0
            })
            .collect();
        assert!(!bands.is_empty(), "the ring has a band inside the edge");
        for band in bands {
            let insets = [
                band.left() - bounds.left(),
                band.top() - bounds.top(),
                bounds.right() - band.right(),
                bounds.bottom() - band.bottom(),
            ];
            let first = insets[0];
            assert!(
                first > 0.0 && insets.iter().all(|inset| (inset - first).abs() < 0.01),
                "{insets:?} in from the edges"
            );
        }
    }
}

#[wasm_bindgen_test]
fn a_ring_is_drawn_around_a_control_of_the_page() {
    start();
    let button = button();
    let node = button.layout_node();
    Page::holding(set_in(button)).assert_ringed_inside(node);
}

#[wasm_bindgen_test]
fn a_ring_is_drawn_around_a_control_in_a_dialog() {
    start();
    let button = button();
    let node = button.layout_node();
    let style = LayoutStyle::new().flex_column().absolute_fill();
    let dialog = Overlay::new(style, || Ok(vec![set_in(button)])).expect("the dialog builds");
    Page::holding(box_item(dialog)).assert_ringed_inside(node);
}

#[wasm_bindgen_test]
fn a_ring_stays_around_a_box_as_its_content_scrolls() {
    start();
    let tall = Container::new(LayoutStyle::new().height(400.0), vec![]).expect("it builds");
    let style = LayoutStyle::new().width(120.0).height(80.0).shrink(0.0);
    let area = LayoutScrollArea::new(style, box_item(tall)).expect("the area builds");
    let node = area.layout_node();
    let mut page = Page::holding(set_in(area));
    page.assert_ringed_inside(node);

    page.element(node).set_scroll_top(50);
    page.tree.on_event(&Event::BoxScrolled {
        box_id: ElementId(node.into()),
        x: 0.0,
        y: 50.0,
    });
    page.draw();
    assert_eq!(page.element(node).scroll_top(), 50);
    page.assert_ringed_inside(node);
}
