use super::*;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::LayoutItem;
use crate::styled_container::StyledContainer;
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, ScrollDelta};
use renderer_core::RectStyle;
use std::cell::Cell;
use std::rc::Rc;
use ui_tree::Component;

/// A panel floating over a pane covers it: a wheel that lands on the panel is not the pane's, whether or not the panel wants it. Without this the pane — declared first, painted underneath — takes the event that visually belongs to what is drawn on top of it.
#[test]
fn a_covering_sibling_takes_the_pointer_from_the_one_beneath() {
    reset_layout_runtime();
    let pane_wheels = Rc::new(Cell::new(0u32));
    let sink = pane_wheels.clone();
    let pane = StyledContainer::new(
        LayoutStyle::new().width(400.0).height(400.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_scroll(move |_dx, _dy| sink.set(sink.get() + 1));
    // Declared after the pane and out of flow, so it is painted over it rather than beside it.
    let panel = Container::new(
        LayoutStyle::new()
            .absolute()
            .inset_end(0.0)
            .inset_top(0.0)
            .width(100.0)
            .height(400.0),
        vec![],
    )
    .unwrap();
    let mut root = Container::new(
        LayoutStyle::new().flex_row().width(400.0).height(400.0),
        vec![Box::new(pane), Box::new(panel)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    let wheel = |x: f64| Event::Scrolled {
        delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
        x,
        y: 200.0,
        delivery: Delivery::Direct,
    };
    root.on_event(&wheel(50.0));
    assert_eq!(pane_wheels.get(), 1, "over the pane it is the pane's");
    root.on_event(&wheel(350.0));
    assert_eq!(
        pane_wheels.get(),
        1,
        "over the panel it is the panel's, even though the panel ignored it"
    );
}

/// **What is painted is what can be pressed.** An overlay hangs its marks from a box of no size, so the marks are laid out absolutely and drawn far from the parent that owns them. Hit-testing used to stop at the parent's own rect, so every one of them was visible and unreachable — and a `lazy` block, which is exactly such a box, took a whole editor's areas out of the pointer's reach without changing a pixel.
#[test]
fn a_box_of_no_size_does_not_swallow_what_it_holds() {
    use platform_core::PointerSource;
    reset_layout_runtime();
    let presses = Rc::new(Cell::new(0u32));
    let sink = presses.clone();
    // Placed absolutely, so it is drawn where the layout puts it and not inside the box that holds it.
    let mark = StyledContainer::new(
        LayoutStyle::new()
            .absolute()
            .inset_start(200.0)
            .inset_top(200.0)
            .width(40.0)
            .height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| sink.set(sink.get() + 1));
    let layer = Container::new(
        LayoutStyle::new().absolute().width(0.0).height(0.0),
        vec![Box::new(mark)],
    )
    .unwrap();
    let mut root = Container::new(
        LayoutStyle::new().width(400.0).height(400.0),
        vec![Box::new(layer)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    let press = |x: f64, y: f64| Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    };
    root.on_event(&press(220.0, 220.0));
    root.on_event(&Event::PointerReleased {
        x: 220.0,
        y: 220.0,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    });
    assert_eq!(
        presses.get(),
        1,
        "the mark is where it is drawn, whatever the size of the box holding it"
    );
}

/// The same rule for hover: the pane still receives the move (a drag it started must keep tracking) but must not read a move over the panel as *the pointer is over me*.
#[test]
fn a_covered_pane_is_not_hovered_by_a_move_over_the_panel() {
    use platform_core::PointerSource;
    reset_layout_runtime();
    let at: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    let sink = at.clone();
    let pane = StyledContainer::new(
        LayoutStyle::new().width(400.0).height(400.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_pointer_move(move |x, y| sink.set(Some((x, y))));
    let panel = Container::new(
        LayoutStyle::new()
            .absolute()
            .inset_end(0.0)
            .inset_top(0.0)
            .width(100.0)
            .height(400.0),
        vec![],
    )
    .unwrap();
    let mut root = Container::new(
        LayoutStyle::new().flex_row().width(400.0).height(400.0),
        vec![Box::new(pane), Box::new(panel)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    let moved = |x: f64| Event::PointerMoved {
        x,
        y: 200.0,
        source: PointerSource::Mouse,
    };
    root.on_event(&moved(50.0));
    assert_eq!(at.get(), Some((50.0, 200.0)), "over the pane it tracks");
    at.set(None);
    root.on_event(&moved(350.0));
    assert_eq!(at.get(), None, "the panel is in front of it there");
}

#[test]
fn a_transparent_readout_does_not_stand_between_the_pointer_and_the_pane() {
    use platform_core::PointerSource;
    reset_layout_runtime();
    let wheels = Rc::new(Cell::new(0u32));
    let at: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    let (wheel_sink, move_sink) = (wheels.clone(), at.clone());
    let pane = StyledContainer::new(
        LayoutStyle::new().width(400.0).height(400.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_scroll(move |_dx, _dy| wheel_sink.set(wheel_sink.get() + 1))
    .on_pointer_move(move |x, y| move_sink.set(Some((x, y))));
    let readout = StyledContainer::new(
        LayoutStyle::new()
            .absolute()
            .inset_end(0.0)
            .inset_top(0.0)
            .width(100.0)
            .height(400.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .input_transparent();
    let mut root = Container::new(
        LayoutStyle::new().flex_row().width(400.0).height(400.0),
        vec![Box::new(pane), Box::new(readout)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    root.on_event(&Event::Scrolled {
        delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
        x: 350.0,
        y: 200.0,
        delivery: Delivery::Direct,
    });
    assert_eq!(wheels.get(), 1, "the wheel reached the pane underneath");
    root.on_event(&Event::PointerMoved {
        x: 350.0,
        y: 200.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        at.get(),
        Some((350.0, 200.0)),
        "and the pane is still the thing the pointer is over"
    );
}

#[test]
fn a_control_inside_a_transparent_bar_is_still_hovered() {
    use platform_core::PointerSource;
    reset_layout_runtime();
    let pane_at: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    let button_at: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    let (pane_sink, button_sink) = (pane_at.clone(), button_at.clone());
    let pane = StyledContainer::new(
        LayoutStyle::new().width(400.0).height(400.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_pointer_move(move |x, y| pane_sink.set(Some((x, y))));
    let button = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_pointer_move(move |x, y| button_sink.set(Some((x, y))));
    let bar = StyledContainer::new(
        LayoutStyle::new()
            .absolute()
            .inset_top(0.0)
            .width(400.0)
            .height(40.0),
        |_r| RectStyle::default(),
        vec![Box::new(button)],
    )
    .unwrap()
    .input_transparent();
    let mut root = Container::new(
        LayoutStyle::new().flex_row().width(400.0).height(400.0),
        vec![Box::new(pane), Box::new(bar)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    root.on_event(&Event::PointerMoved {
        x: 30.0,
        y: 15.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        button_at.get(),
        Some((30.0, 15.0)),
        "the button in the bar is hovered"
    );
    assert_eq!(
        pane_at.get(),
        Some((30.0, 15.0)),
        "and the pane under it goes on tracking"
    );
}

/// Crossing the window border does not lift a button. A drag that outlives the border — which is the point of measuring one from its press — asks this registry which button started it on every move, and clearing here would answer "none" in the middle of the gesture. Losing the *focus* is the case where the release genuinely never arrives, and that one still clears.
#[test]
fn cursor_leaving_the_window_does_not_forget_a_held_button() {
    use platform_core::{PointerButton, PointerSource};

    reset_pointer();
    observe_pointer(&Event::PointerPressed {
        x: 10.0,
        y: 10.0,
        button: PointerButton::Secondary,
        source: PointerSource::Mouse,
        count: None,
    });
    observe_pointer(&Event::CursorLeft);
    assert!(
        pointer_buttons().secondary,
        "the button that armed the drag is still down"
    );

    observe_pointer(&Event::FocusChanged { is_focused: false });
    assert!(
        !pointer_buttons().any(),
        "the release outside the window still clears the button"
    );
}

fn pressed_through(
    panel: impl FnOnce() -> Box<dyn LayoutItem>,
    gate: impl FnOnce(layout_core::NodeId),
) -> u32 {
    reset_layout_runtime();
    let presses = Rc::new(Cell::new(0u32));
    let sink = presses.clone();
    let pane = StyledContainer::new(
        LayoutStyle::new().width(400.0).height(400.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| sink.set(sink.get() + 1));
    let panel = panel();
    gate(panel.layout_node());
    let mut root = Container::new(
        LayoutStyle::new().flex_row().width(400.0).height(400.0),
        vec![Box::new(pane), panel],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    for event in [
        Event::PointerPressed {
            x: 350.0,
            y: 200.0,
            button: platform_core::PointerButton::Primary,
            source: platform_core::PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x: 350.0,
            y: 200.0,
            button: platform_core::PointerButton::Primary,
            source: platform_core::PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ] {
        root.on_event(&event);
    }
    presses.get()
}

fn floating_panel() -> LayoutStyle {
    LayoutStyle::new()
        .absolute()
        .inset_end(0.0)
        .inset_top(0.0)
        .width(100.0)
        .height(400.0)
}

/// An inert box is input-transparent everywhere, including to the sibling beneath it: a faded layer must not catch the press meant for what shows through it.
#[test]
fn an_inert_box_over_a_pressable_sibling_lets_the_press_through() {
    let inert = || -> Box<dyn LayoutItem> {
        Box::new(
            StyledContainer::new(floating_panel(), |_r| RectStyle::default(), vec![])
                .unwrap()
                .inert(|| true),
        )
    };
    assert_eq!(pressed_through(inert, |_| {}), 1);
}

/// The same when the gate is not the box's own — a list or a presence keeping it mounted while it leaves — and the box itself would otherwise occlude.
#[test]
fn a_box_gated_by_another_owner_lets_the_press_through() {
    let mut handle = crate::input_region::InputHandle::new();
    let presses = pressed_through(
        || Box::new(Container::new(floating_panel(), vec![]).unwrap()),
        |node| handle.gate(node, Some(Rc::new(|| true)), None),
    );
    assert_eq!(presses, 1);
}

/// Without a gate the same box still covers, so the two tests above prove the gate and not the layout.
#[test]
fn an_ungated_box_over_a_pressable_sibling_takes_the_press() {
    let presses = pressed_through(
        || Box::new(Container::new(floating_panel(), vec![]).unwrap()),
        |_| {},
    );
    assert_eq!(presses, 0);
}

/// Where a scroll gesture ended is a point like any other, so it lands in the space a subtree is mapped into; a scroll area that started its fling there would otherwise hear it at the window's coordinates.
#[test]
fn a_scroll_end_is_mapped_like_the_scroll_before_it() {
    let at = |event: Option<Event>| match event {
        Some(Event::ScrollEnded { x, y }) => Some((x, y)),
        _ => None,
    };
    let ended = Event::ScrollEnded { x: 70.0, y: 90.0 };
    assert_eq!(
        at(transform_pointer(
            &ended,
            Transform {
                a: 2.0,
                d: 2.0,
                e: 30.0,
                f: 50.0,
                ..Transform::IDENTITY
            }
        )),
        Some((20.0, 20.0))
    );
    assert_eq!(at(offset_pointer(&ended, 10.0, 40.0)), Some((60.0, 50.0)));
}

#[test]
fn the_pointer_is_where_the_last_move_press_or_release_put_it() {
    use platform_core::{PointerButton, PointerSource};

    reset_pointer();
    assert_eq!(pointer_position(), None);
    observe_pointer(&Event::PointerMoved {
        x: 12.0,
        y: 34.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(pointer_position(), Some((12.0, 34.0)));
    observe_pointer(&Event::PointerPressed {
        x: 56.0,
        y: 78.0,
        button: PointerButton::Secondary,
        source: PointerSource::Mouse,
        count: None,
    });
    observe_pointer(&Event::CursorLeft);
    assert_eq!(pointer_position(), Some((56.0, 78.0)));
    reset_pointer();
    assert_eq!(pointer_position(), None);
}

#[test]
fn the_pointer_is_taken_to_hover_until_the_platform_says_otherwise() {
    assert_eq!(peek_pointer_hover(), PointerHover::Available);
}

#[test]
fn a_reader_of_pointer_hover_follows_each_report_that_changes_it() {
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen.clone();
    reactive_core::effect(move || sink.borrow_mut().push(use_pointer_hover()));
    set_pointer_hover(PointerHover::Unavailable);
    set_pointer_hover(PointerHover::Unavailable);
    set_pointer_hover(PointerHover::Available);
    assert_eq!(
        *seen.borrow(),
        [
            PointerHover::Available,
            PointerHover::Unavailable,
            PointerHover::Available
        ]
    );
    assert_eq!(peek_pointer_hover(), PointerHover::Available);
}
