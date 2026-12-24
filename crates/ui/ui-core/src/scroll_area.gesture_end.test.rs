use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Event, PointerButton, PointerSource};
use renderer_core::RectStyle;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::test_support::tick_at;

const ON_THE_SCROLL: (f64, f64) = (100.0, 100.0);
const ON_THE_BUTTON: (f64, f64) = (250.0, 20.0);

/// A scroll of far more than it shows, with a button beside it that counts its presses.
struct Beside {
    tree: ui_tree::ComponentList,
    viewport: ScrollViewport,
    pressed: Rc<Cell<u32>>,
}

impl Beside {
    fn new() -> Self {
        reset_layout_runtime();
        focus::clear();
        let mut handed = None;
        let scroll =
            LayoutScrollArea::new_with(LayoutStyle::new().width(200.0).height(200.0), |viewport| {
                handed = Some(viewport);
                let content =
                    Container::new(LayoutStyle::new().width(200.0).height(20_000.0), vec![])?;
                Ok(box_item(content))
            })
            .unwrap();
        let pressed = Rc::new(Cell::new(0));
        let count = Rc::clone(&pressed);
        let button = StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .on_press(move |_| count.set(count.get() + 1));
        let row = Container::new(
            LayoutStyle::new().flex_row(),
            vec![box_item(scroll), box_item(button)],
        )
        .unwrap();
        compute_layout(
            row.layout_node(),
            AvailableSpace::Definite(300.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        relayout_if_dirty();
        Self {
            tree: ui_tree::ComponentList::new(row),
            viewport: handed.unwrap(),
            pressed,
        }
    }

    fn offset(&self) -> f32 {
        self.viewport.peek_offset().1
    }

    fn scroll(&mut self, delta: ScrollDelta) {
        let (x, y) = ON_THE_SCROLL;
        self.tree.on_event(&Event::Scrolled {
            delta,
            x,
            y,
            delivery: Delivery::Direct,
        });
    }

    fn press(&mut self, (x, y): (f64, f64), source: PointerSource) {
        self.tree.on_event(&Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source,
            count: None,
        });
    }

    fn release(&mut self, (x, y): (f64, f64), source: PointerSource) {
        self.tree.on_event(&Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source,
            delivery: Delivery::Direct,
        });
    }

    fn lift(&mut self) {
        let (x, y) = ON_THE_SCROLL;
        self.tree.on_event(&Event::ScrollEnded { x, y });
    }

    /// Two fingers, or one on the screen, moving the content fast up the view.
    fn stroke(&mut self) {
        for _ in 0..8 {
            self.scroll(ScrollDelta::Pixels { x: 0.0, y: -12.0 });
            frames(1);
        }
    }

    fn click_the_button(&mut self) {
        self.press(ON_THE_BUTTON, PointerSource::Mouse);
        frames(2);
        self.release(ON_THE_BUTTON, PointerSource::Mouse);
        assert_eq!(self.pressed.get(), 1, "the button took the press");
    }
}

fn frames(count: u32) {
    for _ in 0..count {
        tick_at(reactive_core::thread_clock_now() + Duration::from_millis(16));
        relayout_if_dirty();
    }
}

#[test]
fn a_click_elsewhere_leaves_a_scroll_where_the_wheel_took_it() {
    let mut beside = Beside::new();
    for _ in 0..6 {
        beside.scroll(ScrollDelta::Lines { x: 0.0, y: -3.0 });
        frames(3);
    }
    frames(60);
    let rested = beside.offset();
    assert!(rested > 0.0, "the wheel moved it");

    beside.click_the_button();
    frames(60);

    assert_eq!(beside.offset(), rested);
}

#[test]
fn a_click_elsewhere_right_after_a_touchpad_that_reports_no_end_leaves_the_scroll_where_it_is() {
    let mut beside = Beside::new();
    beside.stroke();
    let left_at = beside.offset();
    assert!(left_at > 0.0, "the touchpad moved it");

    beside.click_the_button();
    frames(60);

    assert_eq!(beside.offset(), left_at);
}

#[test]
fn fingers_that_rest_on_a_touchpad_before_they_leave_it_carry_nothing() {
    let mut beside = Beside::new();
    beside.stroke();
    frames(30);
    let rested = beside.offset();

    beside.lift();
    frames(60);

    assert_eq!(beside.offset(), rested);
}

#[test]
fn a_finger_that_rests_on_the_screen_before_it_leaves_carries_nothing() {
    let mut beside = Beside::new();
    let finger = PointerSource::Touch { id: 1 };
    beside.press(ON_THE_SCROLL, finger.clone());
    beside.stroke();
    frames(30);
    let rested = beside.offset();
    assert!(rested > 0.0, "the finger moved it");

    beside.release(ON_THE_SCROLL, finger);
    frames(60);

    assert_eq!(beside.offset(), rested);
}

#[test]
fn a_finger_that_leaves_the_screen_moving_carries_the_scroll_on() {
    let mut beside = Beside::new();
    let finger = PointerSource::Touch { id: 1 };
    beside.press(ON_THE_SCROLL, finger.clone());
    beside.stroke();
    let left_at = beside.offset();

    beside.release(ON_THE_SCROLL, finger);
    frames(60);

    assert!(beside.offset() > left_at);
}
