use layout_core::LayoutStyle;
use platform_core::{
    Location, LocationFormat, location_history, page_anchor, receive_location_history,
};
use reactive_core::signal;
use ui_tree::RenderNode;

use super::*;
use crate::canvas::Canvas;
use crate::container::Container;
use crate::context::reset_layout_runtime;
use crate::layout_item::box_item;
use crate::link::{follow_link, reader_moved};
use crate::scroll_page::ScrollPage;

fn at(path: &str) -> Location {
    LocationFormat::root().parse(path).unwrap()
}

fn block(height: f32) -> Canvas {
    Canvas::new(LayoutStyle::new().width(400.0).height(height), |_| {
        RenderNode::Empty
    })
    .unwrap()
}

/// A page with 1000px above the anchor `name` and 1000px below it, laid out in a 400×300 window.
fn page_with(name: impl Fn() -> String + 'static) -> ScrollPage {
    let column = Container::column(vec![
        box_item(block(1000.0)),
        box_item(block(100.0).page_anchor(name)),
        box_item(block(1000.0)),
    ])
    .unwrap();
    let mut page = ScrollPage::new(Box::new(column)).unwrap();
    page.relayout(400.0, 300.0);
    page
}

fn offset(page: &ScrollPage) -> (f32, f32) {
    page.viewport().peek_offset()
}

#[test]
fn a_link_to_an_anchor_brings_it_to_the_top_and_adds_an_entry() {
    reset_layout_runtime();
    receive_location_history(vec![at("/es")]);
    let page = page_with(|| "contact".into());
    assert!(follow_link(&page_anchor("contact")));
    assert_eq!(offset(&page), (0.0, 1000.0));
    assert_eq!(location_history(), [at("/es"), at("/es#contact")]);
    assert!(
        !follow_link(&page_anchor("nowhere")),
        "no box answers to it"
    );
}

#[test]
fn an_address_naming_an_anchor_reveals_it_once_the_page_is_there() {
    reset_layout_runtime();
    receive_location_history(vec![at("/es#contact")]);
    let page = page_with(|| "contact".into());
    assert_eq!(offset(&page), (0.0, 1000.0));
}

#[test]
fn the_reader_moving_the_page_ends_the_arrival() {
    reset_layout_runtime();
    receive_location_history(vec![at("/#contact")]);
    let mut page = page_with(|| "contact".into());
    reader_moved();
    page.viewport().scroll_to(0.0, 10.0);
    page.relayout(400.0, 280.0);
    assert_eq!(offset(&page), (0.0, 10.0));
}

#[test]
fn an_anchor_name_follows_what_it_reads_and_reaches_the_element() {
    reset_layout_runtime();
    receive_location_history(vec![at("/")]);
    let name = signal(String::from("simulacion"));
    let target = block(10.0).page_anchor(move || name.get());
    let node = target.layout_node();
    let anchor_of = || crate::annotation::peek(node).and_then(|a| a.page_anchor);
    assert_eq!(anchor_of().as_deref(), Some("simulacion"));
    assert!(crate::link::has_page_anchor("simulacion"));
    name.set(String::from("simulation"));
    assert_eq!(anchor_of().as_deref(), Some("simulation"));
    assert!(!crate::link::has_page_anchor("simulacion"));
    assert!(crate::link::has_page_anchor("simulation"));
    drop(target);
}

#[test]
fn a_renamed_anchor_takes_the_address_and_the_arrival_with_it() {
    reset_layout_runtime();
    receive_location_history(vec![at("/"), at("/#simulacion")]);
    let name = signal(String::from("simulacion"));
    let above = block(1000.0);
    let above_node = above.layout_node();
    let column = Container::column(vec![
        box_item(above),
        box_item(block(100.0).page_anchor(move || name.get())),
        box_item(block(1000.0)),
    ])
    .unwrap();
    let mut page = ScrollPage::new(Box::new(column)).unwrap();
    page.relayout(400.0, 300.0);
    name.set("simulation".into());
    assert_eq!(location_history(), [at("/"), at("/#simulation")]);
    crate::context::set_layout_style(above_node, LayoutStyle::new().width(400.0).height(1200.0))
        .unwrap();
    page.relayout(400.0, 300.0);
    assert_eq!(
        offset(&page),
        (0.0, 1200.0),
        "the arrival keeps pulling the page toward the anchor under its new name"
    );
}

#[test]
fn an_anchor_near_the_end_of_a_short_page_leaves_the_view_at_the_end() {
    reset_layout_runtime();
    receive_location_history(vec![at("/")]);
    let column = Container::column(vec![
        box_item(block(400.0)),
        box_item(block(100.0).page_anchor(|| String::from("end"))),
        box_item(block(50.0)),
    ])
    .unwrap();
    let mut page = ScrollPage::new(Box::new(column)).unwrap();
    page.relayout(400.0, 300.0);
    assert!(follow_link(&page_anchor("end")));
    let furthest = page
        .viewport()
        .max_offset_y()
        .expect("the page is laid out");
    assert_eq!(
        offset(&page).1,
        furthest,
        "the page is not scrolled past its end"
    );
}

/// An anchor registered after the address named it, as a place built later registers it, is arrived at once registered, and again each time its place moves, until the reader moves the page.
#[test]
fn an_anchor_registered_after_the_address_named_it_is_arrived_at() {
    reset_layout_runtime();
    receive_location_history(vec![at("/#late")]);
    let revealed = std::rc::Rc::new(std::cell::Cell::new(0));
    let sink = revealed.clone();
    let registration = crate::link::register_page_anchor("late", move || {
        sink.set(sink.get() + 1);
        true
    });
    assert_eq!(revealed.get(), 1, "revealed once registered");
    registration.moved();
    assert_eq!(revealed.get(), 2, "and again when its place moves");
    reader_moved();
    registration.moved();
    assert_eq!(revealed.get(), 2, "until the reader moves the page");
}
