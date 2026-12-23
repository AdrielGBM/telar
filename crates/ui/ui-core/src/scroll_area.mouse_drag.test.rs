use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use layout_core::{AvailableSpace, LayoutStyle, NodeId};
use platform_core::{Event, PointerButton, PointerSource};
use renderer_core::RectStyle;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
use crate::input_region::visible_rect;
use crate::layout_item::{LayoutItem, box_item};
use crate::snap::{Snap, SnapAlign};
use crate::styled_container::StyledContainer;
use crate::test_support::tick_at;

const VIEW: (f32, f32) = (300.0, 200.0);
const ITEM: f32 = 120.0;
const AT: (f64, f64) = (150.0, 20.0);

/// An item [`ITEM`] wide that counts the presses it takes into `pressed`, and the drags it makes itself into `dragged` when it is handed one.
fn item(pressed: &Rc<Cell<u32>>, dragged: Option<&Rc<Cell<u32>>>) -> Box<dyn LayoutItem> {
    let pressed = Rc::clone(pressed);
    let item = StyledContainer::new(
        LayoutStyle::new().width(ITEM).height(40.0).flex_shrink(0.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(focus::Role::Button)
    .on_press(move |_| pressed.set(pressed.get() + 1));
    let item = match dragged {
        Some(dragged) => {
            let dragged = Rc::clone(dragged);
            item.on_drag(move |_, _| dragged.set(dragged.get() + 1))
        }
        None => item,
    };
    box_item(item)
}

struct Row {
    tree: ui_tree::ComponentList,
    viewport: ScrollViewport,
    items: Vec<NodeId>,
    pressed: Rc<Cell<u32>>,
    dragged: Rc<Cell<u32>>,
}

/// A row of six items that snaps at their starts, dragged by a mouse while `drags` and holding items that drag themselves while `own_drags`.
fn row(drags: bool, own_drags: bool) -> Row {
    reset_layout_runtime();
    focus::clear();
    let (pressed, dragged) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let items: Vec<Box<dyn LayoutItem>> = (0..6)
        .map(|_| item(&pressed, own_drags.then_some(&dragged)))
        .collect();
    let nodes = items.iter().map(|item| item.layout_node()).collect();
    let content = Container::new(LayoutStyle::new().flex_row(), items).unwrap();
    let mut handed = None;
    let area = LayoutScrollArea::new_with(
        LayoutStyle::new().width(VIEW.0).height(VIEW.1),
        |viewport| {
            handed = Some(viewport);
            Ok(box_item(content))
        },
    )
    .unwrap()
    .snap(Snap::new(crate::Axis::Horizontal, SnapAlign::Start));
    let area = match drags {
        true => area.drag_scrolls(),
        false => area,
    };
    compute_layout(
        area.layout_node(),
        AvailableSpace::Definite(VIEW.0),
        AvailableSpace::Definite(VIEW.1),
    )
    .unwrap();
    relayout_if_dirty();
    Row {
        tree: ui_tree::ComponentList::new(area),
        viewport: handed.unwrap(),
        items: nodes,
        pressed,
        dragged,
    }
}

fn start_of(node: NodeId) -> f32 {
    visible_rect(node).expect("laid out").x
}

fn settle() {
    let start = reactive_core::thread_clock_now();
    for frame in 1..=40 {
        tick_at(start + Duration::from_millis(16 * frame));
        relayout_if_dirty();
    }
}

/// The mouse pressed on the view, moved `by` px toward the start of the line in steps of `step` px every `every` ms, and let go there.
fn mouse_drag(tree: &mut ui_tree::ComponentList, by: f32, step: f32, every: u64) {
    let mouse = PointerSource::Mouse;
    tree.on_event(&Event::PointerPressed {
        x: AT.0,
        y: AT.1,
        button: PointerButton::Primary,
        source: mouse.clone(),
        count: None,
    });
    let steps = (by.abs() / step).round() as usize;
    let mut x = AT.0;
    for _ in 0..steps {
        reactive_core::advance_clock(Duration::from_millis(every));
        x -= f64::from(step * by.signum());
        tree.on_event(&Event::PointerMoved {
            x,
            y: AT.1,
            source: mouse.clone(),
        });
    }
    tree.on_event(&Event::PointerReleased {
        x,
        y: AT.1,
        button: PointerButton::Primary,
        source: mouse,
        delivery: Delivery::Direct,
    });
    relayout_if_dirty();
}

#[test]
fn a_mouse_dragging_the_content_slides_it_and_lets_it_come_to_rest_at_the_nearest_point() {
    let mut row = row(true, false);
    mouse_drag(&mut row.tree, 100.0, 10.0, 50);
    settle();
    assert_eq!(start_of(row.items[1]), 0.0, "nearer the second item");
    assert_eq!(row.viewport.snapped(), 1);
    assert_eq!(row.pressed.get(), 0, "a drag is no press on the item");
}

#[test]
fn a_mouse_flicking_the_content_carries_it_on_to_the_next_point() {
    let mut row = row(true, false);
    mouse_drag(&mut row.tree, 20.0, 10.0, 8);
    settle();
    assert_eq!(start_of(row.items[1]), 0.0);
    mouse_drag(&mut row.tree, -20.0, 10.0, 8);
    settle();
    assert_eq!(start_of(row.items[0]), 0.0, "and back the other way");
}

#[test]
fn a_mouse_press_that_does_not_move_still_presses_what_it_landed_on() {
    let mut row = row(true, false);
    mouse_drag(&mut row.tree, 2.0, 2.0, 50);
    settle();
    assert_eq!(row.pressed.get(), 1);
    assert_eq!(start_of(row.items[0]), 0.0);
}

#[test]
fn a_scroll_not_asked_to_takes_no_mouse_drag() {
    let mut row = row(false, false);
    mouse_drag(&mut row.tree, 100.0, 10.0, 50);
    settle();
    assert_eq!(start_of(row.items[0]), 0.0);
}

#[test]
fn a_mouse_drag_on_something_that_drags_itself_stays_its_own() {
    let mut row = row(true, true);
    mouse_drag(&mut row.tree, 100.0, 10.0, 50);
    settle();
    assert!(row.dragged.get() > 0, "the item was dragged");
    assert_eq!(start_of(row.items[0]), 0.0, "and the content did not move");
}
