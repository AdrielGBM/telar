//! A box that scrolls whose content a mouse drags, as a document scrolls it: the app moves the box's own scroll under the mouse, past the same threshold as everywhere, and once let go the browser's own smooth scroll takes it to where it comes to rest, the box's snapping back once it is there. A press something inside it takes up stays that thing's.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`: see the crate README.

#![cfg(target_arch = "wasm32")]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use geometry_core::{Align, Size};
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    Axis, ComponentList, Container, LayoutItem, LayoutScrollArea, NodeId, Snap, StyledContainer,
    box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const VIEW: (f32, f32) = (300.0, 200.0);
const ITEM: f32 = 120.0;
const AT: (f64, f64) = (150.0, 20.0);

static POSTED: Mutex<Vec<Event>> = Mutex::new(Vec::new());

struct Row {
    host: web_sys::HtmlElement,
    tree: ComponentList,
    _built: ui_core::OwnedBuild,
    renderer: DomRenderer,
    area: NodeId,
    dragged: Rc<Cell<u32>>,
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// A row of six items [`ITEM`] wide in a view [`VIEW`] wide, that snaps at their starts and is dragged by a mouse, holding items that drag themselves while `own_drags`.
fn row(own_drags: bool) -> Row {
    ui_core::reset_layout_runtime();
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    platform_core::set_event_sink(Arc::new(|event| {
        POSTED
            .lock()
            .expect("the queue is not poisoned")
            .push(event);
    }));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(VIEW.0, VIEW.1));
    let dragged = Rc::new(Cell::new(0));
    let counted = Rc::clone(&dragged);
    let ((tree, area), built) = ui_core::OwnedBuild::run(move || {
        let dragged = counted;
        let items: Vec<Box<dyn LayoutItem>> = (0..6)
            .map(|shade| {
                let item = StyledContainer::new(
                    LayoutStyle::new().width(ITEM).height(40.0).shrink(0.0),
                    move |_| RectStyle::filled(Color::from_rgb_u8(40 * shade, 90, 200), 0.0),
                    vec![],
                )
                .expect("the item builds");
                let dragged = Rc::clone(&dragged);
                match own_drags {
                    true => box_item(item.on_drag(move |_, _| dragged.set(dragged.get() + 1))),
                    false => box_item(item),
                }
            })
            .collect();
        let content =
            Container::new(LayoutStyle::new().flex_row(), items).expect("the content builds");
        let area = LayoutScrollArea::new(
            LayoutStyle::new().width(VIEW.0).height(VIEW.1),
            box_item(content),
        )
        .expect("the row builds")
        .snap(Snap::new(Axis::Horizontal, Align::Start))
        .drag_scrolls();
        let node = area.layout_node();
        ui_core::compute_layout(
            node,
            AvailableSpace::Definite(VIEW.0),
            AvailableSpace::Definite(VIEW.1),
        )
        .expect("the row lays out");
        ui_core::relayout_if_dirty();
        (ComponentList::new(area), node)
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
    let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let mut row = Row {
        host,
        tree,
        _built: built,
        renderer,
        area,
        dragged,
    };
    row.render();
    row
}

impl Row {
    fn render(&mut self) {
        ui_core::relayout_if_dirty();
        let frame = self.tree.commands().clone();
        self.renderer
            .render_frame(&frame, None)
            .expect("the frame reconciled");
    }

    fn scroller(&self) -> web_sys::Element {
        let id = u64::from(self.area);
        self.host
            .query_selector(&format!("[{ID_ATTRIBUTE}=\"{id}\"]"))
            .expect("a valid selector")
            .expect("the row's box is in the document")
    }

    fn offset(&self) -> i32 {
        self.scroller().scroll_left()
    }

    fn snap_type(&self) -> String {
        web_sys::window()
            .expect("a window")
            .get_computed_style(&self.scroller())
            .ok()
            .flatten()
            .and_then(|style| style.get_property_value("scroll-snap-type").ok())
            .unwrap_or_default()
    }

    /// The app hears where the document put the box, as a runner would dispatch it before the next frame.
    fn hear_the_document(&mut self) {
        let events = std::mem::take(&mut *POSTED.lock().expect("the queue is not poisoned"));
        for event in events {
            self.tree.on_event(&event);
        }
    }

    /// The mouse pressed on the view and moved `by` px toward the start of the line in steps of `step` px every `every` ms, each move drawn and heard back, and let go there.
    async fn mouse_drag(&mut self, by: f64, step: f64, every: u64) {
        let mouse = PointerSource::Mouse;
        self.tree.on_event(&Event::PointerPressed {
            x: AT.0,
            y: AT.1,
            button: PointerButton::Primary,
            source: mouse.clone(),
            count: None,
        });
        let mut x = AT.0;
        for _ in 0..(by / step).round() as usize {
            reactive_core::advance_clock(Duration::from_millis(every));
            x -= step;
            self.tree.on_event(&Event::PointerMoved {
                x,
                y: AT.1,
                source: mouse.clone(),
            });
            self.render();
            next_frame().await;
            self.hear_the_document();
        }
        self.tree.on_event(&Event::PointerReleased {
            x,
            y: AT.1,
            button: PointerButton::Primary,
            source: mouse,
            delivery: Delivery::Document,
        });
        self.render();
    }

    /// Frames drawn and the document heard until the box rests at `offset` with its snapping back, or a second and a half has gone.
    async fn settle_at(&mut self, offset: i32) {
        for _ in 0..30 {
            next_frame().await;
            self.hear_the_document();
            self.render();
            if self.offset() == offset && self.snap_type().contains("mandatory") {
                return;
            }
        }
    }
}

impl Drop for Row {
    fn drop(&mut self) {
        self.host.remove();
        ui_core::set_surface_conventions(platform_core::SurfaceConventions::default());
    }
}

async fn next_frame() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .expect("a window")
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 50);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[wasm_bindgen_test]
async fn a_mouse_drag_moves_the_box_and_lets_it_glide_to_the_nearest_point() {
    let mut row = row(false);
    assert!(row.scroller().has_attribute("data-telar-drags"));
    assert!(row.snap_type().contains("mandatory"), "{}", row.snap_type());
    row.tree.on_event(&Event::PointerPressed {
        x: AT.0,
        y: AT.1,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    });
    for step in 1..=10 {
        reactive_core::advance_clock(Duration::from_millis(50));
        row.tree.on_event(&Event::PointerMoved {
            x: AT.0 - 10.0 * f64::from(step),
            y: AT.1,
            source: PointerSource::Mouse,
        });
        row.render();
        next_frame().await;
        row.hear_the_document();
    }
    assert_eq!(row.offset(), 100, "the box follows the mouse");
    assert_eq!(
        row.snap_type(),
        "none",
        "with nothing pulling it to a point"
    );
    row.tree.on_event(&Event::PointerReleased {
        x: AT.0 - 100.0,
        y: AT.1,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Document,
    });
    row.render();
    row.settle_at(ITEM as i32).await;
    assert_eq!(row.offset(), ITEM as i32, "nearer the second item");
    assert!(row.snap_type().contains("mandatory"), "{}", row.snap_type());
}

#[wasm_bindgen_test]
async fn a_mouse_flicking_the_box_carries_it_on_to_the_next_point() {
    let mut row = row(false);
    row.mouse_drag(20.0, 10.0, 8).await;
    row.settle_at(ITEM as i32).await;
    assert_eq!(row.offset(), ITEM as i32);
}

#[wasm_bindgen_test]
async fn a_mouse_drag_on_something_that_drags_itself_stays_its_own() {
    let mut row = row(true);
    row.mouse_drag(100.0, 10.0, 50).await;
    row.settle_at(0).await;
    assert!(row.dragged.get() > 0, "the item was dragged");
    assert_eq!(row.offset(), 0, "and the box did not move");
}

#[wasm_bindgen_test]
async fn the_browser_drags_no_link_or_picture_out_of_the_box() {
    let row = row(false);
    let inner = row
        .scroller()
        .first_element_child()
        .expect("the box holds its content");
    let drag = web_sys::Event::new_with_event_init_dict("dragstart", &{
        let init = web_sys::EventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        init
    })
    .expect("a drag event");
    inner.dispatch_event(&drag).expect("dispatched");
    assert!(drag.default_prevented());
}
