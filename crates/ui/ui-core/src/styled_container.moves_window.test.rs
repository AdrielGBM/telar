use std::cell::Cell;

use layout_core::AvailableSpace;
use platform_core::{Delivery, PointerButton, PointerSource, take_window_commands};

use super::*;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::box_item;

fn press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn to(x: f64, y: f64) -> Event {
    Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    }
}

fn release(x: f64, y: f64) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn asked() -> Vec<WindowCommand> {
    take_window_commands()
        .into_iter()
        .filter(|command| !matches!(command, WindowCommand::SetCursor(_)))
        .collect()
}

fn fresh() {
    reset_layout_runtime();
    focus::clear();
    take_window_commands();
}

/// A 200×40 band that moves the window, holding `children` at its start.
fn band(children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    let band = StyledContainer::new(
        LayoutStyle::row().width(200.0).height(40.0),
        |_| RectStyle::default(),
        children,
    )
    .unwrap()
    .moves_window(true);
    compute_layout(
        band.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();
    band
}

/// A 20×20 box that counts its presses.
fn button(presses: Rc<Cell<u32>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(20.0).height(20.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| presses.set(presses.get() + 1))
}

#[test]
fn a_stroke_from_the_band_moves_the_window_once_it_has_traveled() {
    fresh();
    let mut band = band(vec![]);
    band.on_event(&press(100.0, 20.0));
    band.on_event(&to(102.0, 20.0));
    assert!(asked().is_empty(), "a press that barely moved is a press");
    band.on_event(&to(120.0, 20.0));
    assert_eq!(asked(), [WindowCommand::Drag]);
}

#[test]
fn a_control_in_the_band_keeps_its_press() {
    fresh();
    let presses = Rc::new(Cell::new(0));
    let mut band = band(vec![box_item(button(presses.clone()))]);
    band.on_event(&press(10.0, 10.0));
    band.on_event(&release(10.0, 10.0));
    assert_eq!(presses.get(), 1);
    assert!(asked().is_empty());
}

#[test]
fn a_stroke_from_a_control_that_holds_it_leaves_the_window_where_it_is() {
    fresh();
    let presses = Rc::new(Cell::new(0));
    let mut band = band(vec![box_item(button(presses).holds_stroke())]);
    band.on_event(&press(10.0, 10.0));
    band.on_event(&to(60.0, 10.0));
    band.on_event(&release(60.0, 10.0));
    assert!(!asked().contains(&WindowCommand::Drag));
}
