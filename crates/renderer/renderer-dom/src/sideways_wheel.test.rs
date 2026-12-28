//! A vertical wheel over a box that scrolls only sideways, in a document: a box asked to slides sideways under it, toward the end of the line, as it does on every other target, and leaves the turn to the page where it has nowhere to go that way, where it scrolls down, or where it was not asked.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`: see the crate README.

#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use geometry_core::Size;
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use renderer_core::{Color, RectStyle, RenderBackend};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer, ID_ATTRIBUTE};
use ui_core::{
    ComponentList, Container, LayoutItem, LayoutScrollArea, NodeId, StyledContainer, box_item,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const VIEW: (f32, f32) = (300.0, 100.0);
const ITEM: f32 = 120.0;

/// A `WheelEvent.deltaMode` of lines.
const LINES: u32 = 1;

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// What a row is asked to do and what it holds.
struct Asked {
    sideways: bool,
    item_height: f32,
}

/// A row of six items [`ITEM`] wide in a view [`VIEW`] wide, shown in a document, its view's element and the host it is drawn into.
struct Row {
    host: web_sys::HtmlElement,
    scroller: web_sys::Element,
    _built: ui_core::OwnedBuild,
    _renderer: DomRenderer,
}

impl Drop for Row {
    fn drop(&mut self) {
        self.host.remove();
        ui_core::set_direction(Direction::Ltr);
    }
}

fn row(asked: Asked, direction: Direction) -> Row {
    ui_core::reset_layout_runtime();
    ui_core::init_surface_text_metrics(Arc::new(CanvasTextMetrics));
    ui_core::set_surface_conventions(platform_core::SurfaceConventions::default().as_document());
    ui_core::set_surface_size(Size::new(VIEW.0, VIEW.1));
    ui_core::set_direction(direction);
    let Asked {
        sideways,
        item_height,
    } = asked;
    let ((tree, area), built) = ui_core::OwnedBuild::run(move || {
        let items: Vec<Box<dyn LayoutItem>> = (0..6)
            .map(|shade| {
                box_item(
                    StyledContainer::new(
                        LayoutStyle::new()
                            .width(ITEM)
                            .height(item_height)
                            .shrink(0.0),
                        move |_| RectStyle::filled(Color::from_rgb_u8(40 * shade, 90, 200), 0.0),
                        vec![],
                    )
                    .expect("the item builds"),
                )
            })
            .collect();
        let content =
            Container::new(LayoutStyle::new().flex_row(), items).expect("the content builds");
        let area = LayoutScrollArea::new(
            LayoutStyle::new().width(VIEW.0).height(VIEW.1),
            box_item(content),
        )
        .expect("the row builds");
        let area = match sideways {
            true => area.wheel_scrolls_sideways(),
            false => area,
        };
        let node: NodeId = area.layout_node();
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
    host.set_attribute("dir", direction.as_str())
        .expect("the host takes the surface's direction");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    ui_core::relayout_if_dirty();
    renderer
        .render_frame(&tree.commands().clone(), None)
        .expect("the frame reconciled");
    let scroller = host
        .query_selector(&format!("[{ID_ATTRIBUTE}=\"{}\"]", u64::from(area)))
        .expect("a valid selector")
        .expect("the row's view is in the document");
    Row {
        host,
        scroller,
        _built: built,
        _renderer: renderer,
    }
}

fn sideways_row(direction: Direction) -> Row {
    row(
        Asked {
            sideways: true,
            item_height: 40.0,
        },
        direction,
    )
}

/// Turns the wheel over the row's first item, `lines` notches toward the person, holding Shift or not, and says whether the page was left to scroll by it.
fn turn(row: &Row, lines: f64, shift: bool) -> bool {
    let init = web_sys::WheelEventInit::new();
    init.set_delta_y(lines);
    init.set_delta_mode(LINES);
    init.set_shift_key(shift);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event =
        web_sys::WheelEvent::new_with_event_init_dict("wheel", &init).expect("a wheel event");
    let item = row
        .scroller
        .query_selector("*")
        .expect("a valid selector")
        .unwrap_or_else(|| row.scroller.clone());
    item.dispatch_event(&event).expect("the wheel was sent");
    !event.default_prevented()
}

fn offset(row: &Row) -> i32 {
    row.scroller.scroll_left()
}

#[wasm_bindgen_test]
fn a_vertical_wheel_slides_a_row_toward_the_end_of_its_line_and_back() {
    let row = sideways_row(Direction::Ltr);
    assert!(!turn(&row, 3.0, false), "the page is not scrolled as well");
    assert_eq!(offset(&row), 60, "three lines of twenty toward the end");
    assert!(!turn(&row, -1.0, false));
    assert_eq!(offset(&row), 40, "a line back toward the start");
}

#[wasm_bindgen_test]
fn right_to_left_a_vertical_wheel_slides_a_row_leftward() {
    let row = sideways_row(Direction::Rtl);
    assert!(!turn(&row, 3.0, false));
    assert_eq!(
        offset(&row),
        -60,
        "toward the end of a line read right to left"
    );
}

#[wasm_bindgen_test]
fn a_row_with_nowhere_to_go_that_way_leaves_the_wheel_to_the_page() {
    let row = sideways_row(Direction::Ltr);
    assert!(
        turn(&row, -1.0, false),
        "at the start, a turn back is the page's"
    );
    assert_eq!(offset(&row), 0);
    let end = row.scroller.scroll_width() - row.scroller.client_width();
    row.scroller.set_scroll_left(end);
    assert!(
        turn(&row, 1.0, false),
        "at the end, a turn on is the page's"
    );
    assert_eq!(offset(&row), end);
}

#[wasm_bindgen_test]
fn a_row_that_also_scrolls_down_leaves_the_vertical_wheel_to_the_browser() {
    let row = row(
        Asked {
            sideways: true,
            item_height: 2.0 * VIEW.1,
        },
        Direction::Ltr,
    );
    assert!(turn(&row, 3.0, false));
    assert_eq!(offset(&row), 0);
}

#[wasm_bindgen_test]
fn a_row_not_asked_and_a_turn_holding_shift_are_the_browser_s() {
    let plain = row(
        Asked {
            sideways: false,
            item_height: 40.0,
        },
        Direction::Ltr,
    );
    assert!(turn(&plain, 3.0, false), "a row not asked leaves the turn");
    assert_eq!(offset(&plain), 0);
    drop(plain);
    let asked = sideways_row(Direction::Ltr);
    assert!(
        turn(&asked, 3.0, true),
        "Shift already moves a row sideways in a browser"
    );
    assert_eq!(offset(&asked), 0);
}
