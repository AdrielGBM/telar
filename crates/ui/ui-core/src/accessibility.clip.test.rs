use layout_core::{AvailableSpace, LayoutStyle};
use reactive_core::signal;
use renderer_core::{RectStyle, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::LayoutScrollArea;
use crate::styled_container::StyledContainer;
use crate::text::Text;

const ROW: f32 = 30.0;

fn words(text: impl Into<String>, style: LayoutStyle) -> Box<dyn LayoutItem> {
    let text = text.into();
    let style = style.width(80.0).height(16.0);
    let color = renderer_core::Color::BLACK;
    let text = Text::new(
        move || text.clone(),
        style,
        move || TextStyle::new(12.0, color),
    );
    box_item(text.unwrap())
}

fn control(role: Role, text: impl Into<String>) -> Box<dyn LayoutItem> {
    let style = LayoutStyle::new().width(160.0).height(ROW);
    let held = vec![words(text, LayoutStyle::new())];
    let control = StyledContainer::new(style, |_| RectStyle::default(), held).unwrap();
    box_item(control.stop(role).on_press(|_| {}))
}

fn rows(count: usize) -> Vec<Box<dyn LayoutItem>> {
    (0..count)
        .map(|n| control(Role::Option, format!("Row {n}")))
        .collect()
}

/// `items` in a column `height` tall that shows them from `from` down.
fn list(height: f32, from: f32, items: Vec<Box<dyn LayoutItem>>) -> Box<dyn LayoutItem> {
    let content = Container::new(LayoutStyle::new().flex_column(), items).unwrap();
    let style = LayoutStyle::new().width(160.0).height(height).shrink(0.0);
    let offset = (signal(0.0f32), signal(from));
    box_item(LayoutScrollArea::new_keeping(style, offset, |_| Ok(box_item(content))).unwrap())
}

fn read(items: Vec<Box<dyn LayoutItem>>) -> Vec<AccessNode> {
    let root = Container::new(LayoutStyle::new().flex_column(), items).unwrap();
    let node = root.layout_node();
    let room = AvailableSpace::Definite(600.0);
    compute_layout(node, room, room).unwrap();
    snapshot(&ComponentList::new(root).commands())
}

fn names_of(nodes: &[AccessNode], role: Role) -> Vec<&str> {
    let of_role = nodes.iter().filter(|node| node.role == role);
    of_role.map(|node| node.name.as_str()).collect()
}

fn numbered(count: usize) -> Vec<String> {
    (0..count).map(|n| format!("Row {n}")).collect()
}

fn start() {
    reset_layout_runtime();
    focus::clear();
}

/// The rows a list built past its view are drawn, for a pointer and a rasterizer cut away, right where the words under the list are.
#[test]
fn what_stands_under_a_scrolling_list_is_no_part_of_the_rows_out_of_its_view() {
    start();
    let pages = Container::new(LayoutStyle::new().width(160.0).height(ROW), vec![]).unwrap();
    let pages = pages.role(Role::Navigation).a11y_label(|| "Pagination");
    let nodes = read(vec![
        list(45.0, 0.0, rows(6)),
        words("6 rows", LayoutStyle::new()),
        box_item(pages),
    ]);
    assert_eq!(
        names_of(&nodes, Role::Option),
        numbered(6),
        "every row keeps its own name"
    );
    assert_eq!(names_of(&nodes, Role::Label), ["6 rows"]);
    assert_eq!(names_of(&nodes, Role::Navigation), ["Pagination"]);
}

#[test]
fn words_scrolled_out_of_a_list_are_no_part_of_the_control_they_would_stand_on() {
    start();
    let lines = (0..6).map(|n| words(format!("Line {n}"), LayoutStyle::new()));
    let more = control(Role::Button, "More");
    let nodes = read(vec![
        control(Role::Button, "Clear"),
        list(32.0, 32.0, lines.chain([more]).collect()),
    ]);
    assert_eq!(names_of(&nodes, Role::Button), ["Clear", "More"]);
    assert_eq!(names_of(&nodes, Role::Label).len(), 6, "{nodes:#?}");
}

#[test]
fn a_row_its_own_list_shows_and_the_list_around_it_does_not_takes_nothing() {
    start();
    let inner = list(90.0, 0.0, rows(4));
    let nodes = read(vec![
        list(60.0, 0.0, vec![inner]),
        words("4 rows", LayoutStyle::new()),
    ]);
    assert_eq!(names_of(&nodes, Role::Option), numbered(4));
    assert_eq!(names_of(&nodes, Role::Label), ["4 rows"]);
}

#[test]
fn a_row_half_in_view_takes_what_is_laid_over_the_half_that_shows() {
    start();
    let over = |text: &str, top: f32| words(text, LayoutStyle::new().absolute().inset_top(top));
    let nodes = read(vec![
        list(45.0, 0.0, rows(3)),
        over("new", 28.0),
        over("3 rows", 46.0),
    ]);
    assert_eq!(
        names_of(&nodes, Role::Option),
        ["Row 0", "Row 1 new", "Row 2"]
    );
    assert_eq!(names_of(&nodes, Role::Label), ["3 rows"]);
}

/// What hides the two alike says nothing of one against the other.
#[test]
fn a_control_out_of_view_is_still_named_by_the_words_laid_over_it_in_the_same_list() {
    start();
    let face = control(Role::Option, "Drafts");
    let count = words("3 unread", LayoutStyle::new().absolute().inset_top(0.0));
    let held = Container::new(LayoutStyle::new().flex_column(), vec![face, count]).unwrap();
    let mut items = rows(4);
    items.push(box_item(held));
    let nodes = read(vec![list(45.0, 0.0, items)]);
    assert_eq!(
        names_of(&nodes, Role::Option).last(),
        Some(&"Drafts 3 unread")
    );
}
