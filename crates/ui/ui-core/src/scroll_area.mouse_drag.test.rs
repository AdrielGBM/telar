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
use crate::snap::Snap;
use crate::styled_container::StyledContainer;
use crate::test_support::tick_at;
use geometry_core::Align;

const VIEW: (f32, f32) = (300.0, 200.0);
const ITEM: f32 = 120.0;
const AT: (f64, f64) = (150.0, 20.0);

/// An item [`ITEM`] wide that counts the presses it takes into `pressed`, and the drags it makes itself into `dragged` when it is handed one.
fn item(pressed: &Rc<Cell<u32>>, dragged: Option<&Rc<Cell<u32>>>) -> Box<dyn LayoutItem> {
    let pressed = Rc::clone(pressed);
    let item = StyledContainer::new(
        LayoutStyle::new().width(ITEM).height(40.0).shrink(0.0),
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
    .snap(Snap::new(crate::Axis::Horizontal, Align::Start));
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
    let x = mouse_held_and_moved(tree, by, step, every);
    tree.on_event(&Event::PointerReleased {
        x,
        y: AT.1,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    });
    relayout_if_dirty();
}

/// The mouse pressed on the view and moved as [`mouse_drag`] moves it, still held, answering where it is across.
fn mouse_held_and_moved(tree: &mut ui_tree::ComponentList, by: f32, step: f32, every: u64) -> f64 {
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
    x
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

/// Element capture on for as long as it lives, as a document backend has it: the document scrolls the boxes, and the app asks it to.
struct AsADocument(bool);

impl AsADocument {
    fn new() -> Self {
        Self(ui_tree::set_element_capture(true))
    }
}

impl Drop for AsADocument {
    fn drop(&mut self) {
        ui_tree::set_element_capture(self.0);
    }
}

impl Row {
    /// What the row's scroll tells a document about itself: the offset it asks for, and where the document's own scrolling comes to rest.
    fn told_to_document(&mut self) -> (Option<renderer_core::ScrollTo>, bool, bool) {
        self.tree
            .commands()
            .iter()
            .find_map(|command| match command {
                renderer_core::DrawCommand::PushElement { element } if element.scrolls => Some((
                    element.scroll_to,
                    element.snap.is_some(),
                    element.dragged_by_mouse,
                )),
                _ => None,
            })
            .expect("the row's scroll is an element")
    }

    /// The document scrolled the row's box to `x`, as it reports every offset it puts the box at.
    fn scrolled_by_document(&mut self, x: f32) {
        self.tree.on_event(&Event::BoxScrolled {
            box_id: renderer_core::ElementId(self.viewport.area().into()),
            x,
            y: 0.0,
        });
        relayout_if_dirty();
    }
}

#[test]
fn on_a_document_a_mouse_drag_asks_it_for_each_offset_and_holds_off_its_snapping_until_the_glide_to_a_point_arrives()
 {
    let _document = AsADocument::new();
    let mut row = row(true, false);
    assert_eq!(row.told_to_document(), (None, true, true));
    mouse_held_and_moved(&mut row.tree, 100.0, 10.0, 50);
    relayout_if_dirty();
    assert_eq!(
        row.told_to_document(),
        (Some(renderer_core::ScrollTo::at(100.0, 0.0)), false, true),
        "the content follows the mouse, with nothing pulling it to a point"
    );
    row.scrolled_by_document(100.0);
    row.tree.on_event(&Event::PointerReleased {
        x: AT.0 - 100.0,
        y: AT.1,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    });
    relayout_if_dirty();
    assert_eq!(
        row.told_to_document(),
        (
            Some(renderer_core::ScrollTo::gliding(ITEM, 0.0)),
            false,
            true
        ),
        "let go, it glides to the nearer point"
    );
    row.scrolled_by_document(110.0);
    assert_eq!(
        row.told_to_document(),
        (None, false, true),
        "still on its way"
    );
    assert_eq!(
        row.viewport.snapped(),
        1,
        "already resting at where it goes"
    );
    row.scrolled_by_document(ITEM);
    assert_eq!(
        row.told_to_document(),
        (None, true, true),
        "arrived, it snaps again"
    );
    assert_eq!(row.pressed.get(), 0, "a drag is no press on the item");
}

#[test]
fn on_a_document_a_mouse_drag_on_something_that_drags_itself_stays_its_own() {
    let _document = AsADocument::new();
    let mut row = row(true, true);
    mouse_drag(&mut row.tree, 100.0, 10.0, 50);
    assert!(row.dragged.get() > 0, "the item was dragged");
    assert_eq!(
        row.told_to_document(),
        (None, true, true),
        "and the content was not"
    );
}

/// Whatever gives the drag up puts the content back where the press found it, and moving on and letting go afterwards take it nowhere.
#[test]
fn a_mouse_drag_given_up_puts_the_content_back() {
    for given_up_by in [
        Event::KeyPressed {
            key: platform_core::Key::Named(platform_core::NamedKey::Escape),
            modifiers: platform_core::ModifiersState::default(),
            unmodified: None,
            delivery: Delivery::Direct,
        },
        Event::PointerPressed {
            x: 50.0,
            y: AT.1,
            button: PointerButton::Secondary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::FocusChanged { is_focused: false },
    ] {
        let (mut row, _built) = crate::OwnedBuild::run(|| row(true, false));
        mouse_drag(&mut row.tree, 100.0, 10.0, 50);
        settle();
        let x = mouse_held_and_moved(&mut row.tree, 100.0, 10.0, 8);
        relayout_if_dirty();
        assert_ne!(start_of(row.items[1]), 0.0, "it follows the mouse");

        if crate::dispatch_overlays(&given_up_by) != EventResult::Handled {
            row.tree.on_event(&given_up_by);
        }
        settle();
        assert_eq!(start_of(row.items[1]), 0.0, "{given_up_by:?}");

        row.tree.on_event(&Event::PointerMoved {
            x: x - 90.0,
            y: AT.1,
            source: PointerSource::Mouse,
        });
        row.tree.on_event(&Event::PointerReleased {
            x: x - 90.0,
            y: AT.1,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
        settle();
        assert_eq!(start_of(row.items[1]), 0.0, "{given_up_by:?}");
        assert_eq!(row.pressed.get(), 0, "nor is it a press on the item");
    }
}
