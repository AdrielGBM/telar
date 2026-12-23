use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use layout_core::AvailableSpace;
use platform_core::{Delivery, PointerSource, ScrollDelta, TAP_SLOP};
use reactive_core::{advance_clock, fire_timers};
use theme_core::use_theme_tokens;

use super::*;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::pointer::{observe_pointer, reset_pointer};
use crate::scroll_area::LayoutScrollArea;

const FINGER: PointerSource = PointerSource::Touch { id: 1 };

fn pressed(x: f64, y: f64, button: PointerButton, source: PointerSource) -> Event {
    Event::PointerPressed {
        x,
        y,
        button,
        source,
        count: None,
    }
}

fn released(x: f64, y: f64, button: PointerButton, source: PointerSource) -> Event {
    Event::PointerReleased {
        x,
        y,
        button,
        source,
        delivery: Delivery::Direct,
    }
}

fn moved(x: f64, y: f64, source: PointerSource) -> Event {
    Event::PointerMoved { x, y, source }
}

/// Delivers `event` as the runner does, the pointer registry hearing it first.
fn send(root: &mut StyledContainer, event: Event) -> EventResult {
    observe_pointer(&event);
    root.on_event(&event)
}

fn hold_for(by: Duration) {
    advance_clock(by);
    fire_timers();
}

fn long_press_time() -> Duration {
    use_theme_tokens().motion_long_press()
}

/// How far short of the long press a finger is checked as not having pressed long yet.
const STEP: Duration = Duration::from_millis(1);

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let count = Rc::new(Cell::new(0));
    let sink = Rc::clone(&count);
    (count, move || sink.set(sink.get() + 1))
}

type Asked = Rc<RefCell<Vec<(f32, f32)>>>;

fn asked() -> (Asked, impl Fn(f32, f32) + 'static) {
    let asked: Asked = Rc::default();
    let sink = Rc::clone(&asked);
    (asked, move |x, y| sink.borrow_mut().push((x, y)))
}

fn plain(width: f32, height: f32, children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().flex_column().width(width).height(height),
        |_| RectStyle::default(),
        children,
    )
    .unwrap()
}

fn lay_out(root: &StyledContainer) {
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
}

fn fresh() {
    reset_layout_runtime();
    reset_pointer();
}

#[test]
fn a_finger_held_still_asks_for_the_context_menu_where_it_pressed_once_the_token_has_passed() {
    fresh();
    let (long_presses, on_long_press) = counter();
    let (menus, on_context_menu) = asked();
    let mut area = plain(200.0, 100.0, vec![])
        .on_long_press(on_long_press)
        .on_context_menu(on_context_menu);
    lay_out(&area);

    send(
        &mut area,
        pressed(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    hold_for(long_press_time() - STEP);
    assert_eq!(long_presses.get(), 0, "not yet");
    assert!(menus.borrow().is_empty());

    hold_for(STEP);
    assert_eq!(long_presses.get(), 1);
    assert_eq!(*menus.borrow(), vec![(40.0, 30.0)]);

    hold_for(long_press_time());
    send(
        &mut area,
        released(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    assert_eq!(long_presses.get(), 1, "one press, one long press");
}

#[test]
fn lifting_the_finger_after_a_long_press_taps_nothing_it_held_or_sat_in() {
    fresh();
    let (inner_taps, on_inner) = counter();
    let (outer_taps, on_outer) = counter();
    let (menus, on_context_menu) = asked();
    let button = plain(60.0, 40.0, vec![]).on_press(move |_| on_inner());
    let area = plain(200.0, 100.0, vec![Box::new(button)]).on_context_menu(on_context_menu);
    let mut card = plain(200.0, 100.0, vec![Box::new(area)]).on_press(move |_| on_outer());
    lay_out(&card);

    send(
        &mut card,
        pressed(20.0, 20.0, PointerButton::Primary, FINGER),
    );
    hold_for(long_press_time());
    assert_eq!(
        menus.borrow().len(),
        1,
        "the button took the tap, not the long press"
    );
    assert_eq!(
        send(
            &mut card,
            released(20.0, 20.0, PointerButton::Primary, FINGER)
        ),
        EventResult::Handled
    );
    assert_eq!(inner_taps.get(), 0, "the button under the finger");
    assert_eq!(outer_taps.get(), 0, "the card around it");

    send(
        &mut card,
        pressed(20.0, 20.0, PointerButton::Primary, FINGER),
    );
    send(
        &mut card,
        released(20.0, 20.0, PointerButton::Primary, FINGER),
    );
    assert_eq!(inner_taps.get(), 1, "the next tap is a tap again");
}

#[test]
fn a_short_press_taps_and_asks_for_nothing() {
    fresh();
    let (taps, on_press) = counter();
    let (menus, on_context_menu) = asked();
    let mut area = plain(200.0, 100.0, vec![])
        .on_press(move |_| on_press())
        .on_context_menu(on_context_menu);
    lay_out(&area);

    send(
        &mut area,
        pressed(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    hold_for(long_press_time() / 2);
    send(
        &mut area,
        released(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    hold_for(long_press_time());
    assert_eq!(taps.get(), 1);
    assert!(
        menus.borrow().is_empty(),
        "lifting the finger ended the wait"
    );
}

#[test]
fn moving_past_the_tap_slop_ends_a_long_press_and_moving_within_it_does_not() {
    fresh();
    let (menus, on_context_menu) = asked();
    let mut area = plain(200.0, 100.0, vec![]).on_context_menu(on_context_menu);
    lay_out(&area);

    send(
        &mut area,
        pressed(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    send(
        &mut area,
        moved(40.0 + f64::from(TAP_SLOP) + 1.0, 30.0, FINGER),
    );
    send(&mut area, moved(40.0, 30.0, FINGER));
    hold_for(long_press_time());
    assert!(menus.borrow().is_empty(), "the stroke traveled");
    send(
        &mut area,
        released(40.0, 30.0, PointerButton::Primary, FINGER),
    );

    send(
        &mut area,
        pressed(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    send(
        &mut area,
        moved(40.0 + f64::from(TAP_SLOP) - 1.0, 30.0, FINGER),
    );
    hold_for(long_press_time());
    assert_eq!(*menus.borrow(), vec![(40.0, 30.0)], "a finger trembles");
}

#[test]
fn a_drag_taking_the_stroke_ends_a_long_press_inside_it() {
    fresh();
    let (menus, on_context_menu) = asked();
    let (drags, on_drag) = counter();
    let area = plain(200.0, 100.0, vec![]).on_context_menu(on_context_menu);
    let mut sheet = plain(200.0, 100.0, vec![Box::new(area)])
        .on_drag(move |_, _| on_drag())
        .drag_threshold(TAP_SLOP / 2.0);
    lay_out(&sheet);

    send(
        &mut sheet,
        pressed(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    send(
        &mut sheet,
        moved(40.0, 30.0 + f64::from(TAP_SLOP) * 0.75, FINGER),
    );
    hold_for(long_press_time());
    assert!(drags.get() > 0, "the stroke is the sheet's drag");
    assert!(
        menus.borrow().is_empty(),
        "still within the tap slop, but a drag"
    );
}

#[test]
fn a_scroll_taking_the_stroke_ends_a_long_press_around_it() {
    fresh();
    let (menus, on_context_menu) = asked();
    let content = plain(200.0, 1000.0, vec![]);
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(100.0),
        Box::new(content),
    )
    .unwrap();
    let mut area = plain(200.0, 100.0, vec![Box::new(scroll)]).on_context_menu(on_context_menu);
    lay_out(&area);

    send(
        &mut area,
        pressed(40.0, 50.0, PointerButton::Primary, FINGER),
    );
    let (scrolled, step) = (TAP_SLOP / 3.0 + 0.1, f64::from(TAP_SLOP) / 3.0 - 0.1);
    for travel in 1..=3 {
        send(
            &mut area,
            Event::Scrolled {
                delta: ScrollDelta::Pixels {
                    x: 0.0,
                    y: -scrolled,
                },
                x: 40.0,
                y: 50.0 - step * f64::from(travel),
                delivery: Delivery::Direct,
            },
        );
        send(
            &mut area,
            moved(40.0, 50.0 - step * f64::from(travel), FINGER),
        );
    }
    hold_for(long_press_time());
    assert!(
        menus.borrow().is_empty(),
        "the list scrolled past the tap slop under a finger whose own moves fell short of it"
    );
}

#[test]
fn a_mouse_held_still_is_a_press_like_any_other() {
    fresh();
    let (taps, on_press) = counter();
    let (long_presses, on_long_press) = counter();
    let (menus, on_context_menu) = asked();
    let mut area = plain(200.0, 100.0, vec![])
        .on_press(move |_| on_press())
        .on_long_press(on_long_press)
        .on_context_menu(on_context_menu);
    lay_out(&area);

    let mouse = PointerSource::Mouse;
    send(
        &mut area,
        pressed(40.0, 30.0, PointerButton::Primary, mouse.clone()),
    );
    hold_for(long_press_time() * 2);
    send(
        &mut area,
        released(40.0, 30.0, PointerButton::Primary, mouse),
    );
    assert_eq!(long_presses.get(), 0);
    assert!(menus.borrow().is_empty());
    assert_eq!(taps.get(), 1, "the release still taps");
}

#[test]
fn a_box_answering_only_context_menus_leaves_a_primary_press_to_the_box_around() {
    fresh();
    let (taps, on_press) = counter();
    let (_, on_context_menu) = asked();
    let area = plain(200.0, 100.0, vec![]).on_context_menu(on_context_menu);
    let mut card = plain(200.0, 100.0, vec![Box::new(area)]).on_press(move |_| on_press());
    lay_out(&card);

    for source in [PointerSource::Mouse, FINGER] {
        send(
            &mut card,
            pressed(40.0, 30.0, PointerButton::Primary, source.clone()),
        );
        send(
            &mut card,
            released(40.0, 30.0, PointerButton::Primary, source),
        );
    }
    assert_eq!(taps.get(), 2, "a tap by the mouse and one by a finger");
}

#[test]
fn a_secondary_click_asks_for_the_context_menu_where_it_was_pressed() {
    fresh();
    let (menus, on_context_menu) = asked();
    let mut area = plain(200.0, 100.0, vec![]).on_context_menu(on_context_menu);
    lay_out(&area);

    let mouse = PointerSource::Mouse;
    send(
        &mut area,
        pressed(70.0, 20.0, PointerButton::Secondary, mouse.clone()),
    );
    send(
        &mut area,
        released(72.0, 21.0, PointerButton::Secondary, mouse),
    );
    assert_eq!(*menus.borrow(), vec![(70.0, 20.0)]);
}

#[test]
fn the_innermost_box_answering_a_long_press_takes_it() {
    fresh();
    let (outer_menus, on_outer) = asked();
    let (inner_menus, on_inner) = asked();
    let row = plain(200.0, 40.0, vec![]).on_context_menu(on_inner);
    let mut area = plain(200.0, 100.0, vec![Box::new(row)]).on_context_menu(on_outer);
    lay_out(&area);

    send(
        &mut area,
        pressed(20.0, 20.0, PointerButton::Primary, FINGER),
    );
    hold_for(long_press_time());
    send(
        &mut area,
        released(20.0, 20.0, PointerButton::Primary, FINGER),
    );
    assert_eq!(*inner_menus.borrow(), vec![(20.0, 20.0)]);
    assert!(outer_menus.borrow().is_empty());

    send(
        &mut area,
        pressed(20.0, 80.0, PointerButton::Primary, FINGER),
    );
    hold_for(long_press_time());
    assert_eq!(*outer_menus.borrow(), vec![(20.0, 80.0)], "below the row");
}

#[test]
fn the_window_losing_the_pointer_ends_a_long_press() {
    fresh();
    let (menus, on_context_menu) = asked();
    let mut area = plain(200.0, 100.0, vec![]).on_context_menu(on_context_menu);
    lay_out(&area);

    send(
        &mut area,
        pressed(40.0, 30.0, PointerButton::Primary, FINGER),
    );
    send(&mut area, Event::CursorLeft);
    hold_for(long_press_time());
    assert!(menus.borrow().is_empty());
}
