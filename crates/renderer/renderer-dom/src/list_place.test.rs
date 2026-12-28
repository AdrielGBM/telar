//! A list that builds only the rows on screen keeps the row being read where it is in the document's own scroll when rows arrive above it or leave, near its end too, where the browser would hold the scroll at a height the content is leaving.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`: see the crate README.

#![cfg(target_arch = "wasm32")]

use std::sync::{Arc, Mutex};

use geometry_core::Size;
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Event, Role};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    Accessible, ComponentList, LayoutItem, LayoutScrollArea, NodeId, ScrollViewport,
    StyledContainer, VirtualList, VirtualRows, box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const VIEW: f32 = 200.0;
const ROW: f32 = 20.0;

type Make = fn(ScrollViewport, f32) -> VirtualRows<u32>;

const KINDS: [(&str, Make); 2] = [
    ("fixed", VirtualRows::fixed),
    ("measured", VirtualRows::measured),
];

static POSTED: Mutex<Vec<Event>> = Mutex::new(Vec::new());

struct Page {
    host: web_sys::HtmlElement,
    tree: ComponentList,
    renderer: DomRenderer,
    area: NodeId,
    ids: RwSignal<Vec<u32>>,
    _built: ui_core::OwnedBuild,
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// Three hundred rows, each named after its id, in a view ten of them tall.
fn page(make: Make) -> Page {
    ui_core::reset_layout_runtime();
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    platform_core::set_event_sink(Arc::new(|event| {
        POSTED
            .lock()
            .expect("the queue is not poisoned")
            .push(event);
    }));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(VIEW, VIEW));
    let ids = signal((0..300).collect::<Vec<u32>>());
    let ((tree, area), built) = ui_core::OwnedBuild::run(move || {
        let style = LayoutStyle::new().width(VIEW).height(VIEW);
        let area = LayoutScrollArea::new_with(style, |viewport| {
            let list = VirtualList::new(
                LayoutStyle::column(),
                make(viewport, ROW),
                0.0,
                move || ids.get(),
                |id: &u32| *id,
                |_, id| {
                    let id = id.peek();
                    let row = StyledContainer::new(
                        LayoutStyle::new().height(ROW).shrink(0.0),
                        |_| RectStyle::filled(Color::from_rgb_u8(40, 90, 200), 0.0),
                        vec![],
                    )?
                    .role(Role::ListItem)
                    .a11y_label(move || format!("Row {id}"));
                    Ok(box_item(row))
                },
            )?;
            Ok(box_item(list))
        })
        .expect("the list builds");
        let node = area.layout_node();
        ui_core::compute_layout(
            node,
            AvailableSpace::Definite(VIEW),
            AvailableSpace::Definite(VIEW),
        )
        .expect("the list lays out");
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
    let page = Page {
        host,
        tree,
        renderer,
        area,
        ids,
        _built: built,
    };
    page.started()
}

impl Page {
    fn started(mut self) -> Self {
        self.render();
        self
    }

    fn render(&mut self) {
        for _ in 0..8 {
            ui_core::relayout_if_dirty();
        }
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
            .expect("the scroll is in the document")
    }

    /// The reader scrolls the document's box to `y`.
    async fn scroll_to(&mut self, y: f32) {
        self.scroller().set_scroll_top(y as i32);
        self.rest().await;
    }

    async fn change(&mut self, change: impl FnOnce(&mut Vec<u32>)) {
        self.ids.update(change);
        self.render();
        self.rest().await;
    }

    /// Frames drawn while the app hears where the document put the box.
    async fn rest(&mut self) {
        for _ in 0..3 {
            next_frame().await;
            let events = std::mem::take(&mut *POSTED.lock().expect("the queue is not poisoned"));
            for event in events {
                self.tree.on_event(&event);
            }
            self.render();
        }
    }

    /// How far below the top of the view the document draws the row `id`.
    fn top(&self, id: u32) -> f64 {
        let row = self
            .host
            .query_selector(&format!("[aria-label=\"Row {id}\"]"))
            .expect("a valid selector")
            .unwrap_or_else(|| panic!("row {id} is in the document"));
        row.get_bounding_client_rect().y() - self.scroller().get_bounding_client_rect().y()
    }
}

impl Drop for Page {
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
async fn the_document_stays_on_the_row_read_as_rows_come_and_go_above_it() {
    for (kind, make) in KINDS {
        for first in [100, 285] {
            let mut page = page(make);
            page.scroll_to(first as f32 * ROW).await;
            assert_eq!(page.top(first), 0.0, "{kind}: scrolled to {first}");

            page.change(|ids| drop(ids.splice(0..0, 1_000..1_050)))
                .await;
            assert_eq!(page.top(first), 0.0, "{kind}: fifty above {first}");

            page.change(|ids| drop(ids.drain(0..90))).await;
            assert_eq!(page.top(first), 0.0, "{kind}: ninety gone above {first}");
        }
    }
}
