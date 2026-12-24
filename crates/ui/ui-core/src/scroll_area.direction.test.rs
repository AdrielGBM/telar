use geometry_core::Rect;
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle, NodeId};
use platform_core::{Event, Key, ModifiersState, NamedKey, PointerButton, PointerSource};
use renderer_core::DrawCommand;

use super::*;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{
    compute_layout, relayout_if_dirty, reset_layout_runtime, set_direction, set_display,
};
use crate::input_region::visible_rect;
use crate::layout_item::{LayoutItem, box_item};

const VIEW: (f32, f32) = (300.0, 200.0);
const ITEM: f32 = 100.0;

fn item(height: f32) -> Box<dyn LayoutItem> {
    box_item(
        Container::new(
            LayoutStyle::new()
                .width(ITEM)
                .height(height)
                .flex_shrink(0.0),
            vec![],
        )
        .unwrap(),
    )
}

/// A row of `count` items, each [`ITEM`] wide, and their nodes in reading order.
fn row(count: usize) -> (Container, Vec<NodeId>) {
    let items: Vec<Box<dyn LayoutItem>> = (0..count).map(|_| item(40.0)).collect();
    let nodes = items.iter().map(|item| item.layout_node()).collect();
    (
        Container::new(LayoutStyle::new().flex_row(), items).unwrap(),
        nodes,
    )
}

fn area(content: Container) -> (LayoutScrollArea, ScrollViewport) {
    let mut viewport = None;
    let area =
        LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW.0).height(VIEW.1), |handed| {
            viewport = Some(handed);
            Ok(box_item(content))
        })
        .unwrap();
    (area, viewport.unwrap())
}

fn mounted(area: LayoutScrollArea) -> ui_tree::ComponentList {
    let node = area.layout_node();
    compute_layout(
        node,
        AvailableSpace::Definite(VIEW.0),
        AvailableSpace::Definite(VIEW.1),
    )
    .unwrap();
    relayout_if_dirty();
    ui_tree::ComponentList::new(area)
}

fn read_right_to_left() {
    reset_layout_runtime();
    focus::clear();
    set_direction(Direction::Rtl);
}

fn shown(node: NodeId) -> Rect {
    visible_rect(node).expect("laid out")
}

fn wholly_in_view(node: NodeId) -> bool {
    let at = shown(node);
    at.x >= 0.0 && at.x + at.width <= VIEW.0
}

fn out_of_view(node: NodeId) -> bool {
    let at = shown(node);
    at.x + at.width <= 0.0 || at.x >= VIEW.0
}

fn wheel(x: f32, y: f32) -> Event {
    Event::Scrolled {
        delta: ScrollDelta::Pixels { x, y },
        x: 50.0,
        y: 20.0,
        delivery: Delivery::Direct,
    }
}

fn key(key: NamedKey) -> Event {
    Event::KeyPressed {
        key: Key::Named(key),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

fn press_at(x: f32, y: f32) -> Event {
    Event::PointerPressed {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn moved_to(x: f32, y: f32) -> Event {
    Event::PointerMoved {
        x: x as f64,
        y: y as f64,
        source: PointerSource::Mouse,
    }
}

/// The rects the area draws thinner than its bars' lane: its thumbs.
fn bars(tree: &ui_tree::ComponentList) -> Vec<Rect> {
    let lane = ScrollbarStyle::default().width;
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, .. } if rect.width < lane || rect.height < lane => {
                Some(*rect)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn right_to_left_a_row_wider_than_the_area_opens_at_its_first_item() {
    read_right_to_left();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let _tree = mounted(area);

    let first = shown(items[0]);
    assert!(wholly_in_view(items[0]), "the first item shows: {first:?}");
    assert_eq!(
        first.x + first.width,
        VIEW.0,
        "against the right edge, where the row starts"
    );
    assert!(out_of_view(items[4]), "the last waits past the left edge");
}

#[test]
fn right_to_left_the_wheel_carries_a_row_on_to_its_end_and_no_further() {
    read_right_to_left();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let mut tree = mounted(area);

    assert_eq!(
        tree.on_event(&wheel(-50.0, 0.0)),
        EventResult::Ignored,
        "at the start nothing is further right, so the page around the row takes the wheel"
    );
    assert_eq!(tree.on_event(&wheel(5000.0, 0.0)), EventResult::Handled);
    assert!(
        wholly_in_view(items[4]),
        "the last item comes in from the left"
    );
    assert_eq!(shown(items[4]).x, 0.0, "and stops at the left edge");
    assert!(out_of_view(items[0]));
    assert_eq!(
        tree.on_event(&wheel(50.0, 0.0)),
        EventResult::Ignored,
        "at the end the wheel is handed on"
    );
}

#[test]
fn right_to_left_the_side_arrows_move_the_view_the_way_they_point() {
    read_right_to_left();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let mut tree = mounted(area);
    focus::focus_next();

    let before = shown(items[0]).x;
    tree.on_event(&key(NamedKey::ArrowLeft));
    assert!(
        shown(items[0]).x > before,
        "Left looks further left, toward the row's end, so the row moves right"
    );
    tree.on_event(&key(NamedKey::ArrowRight));
    assert_eq!(
        shown(items[0]).x,
        before,
        "and Right goes back to its start"
    );
}

#[test]
fn right_to_left_a_row_that_grows_keeps_its_start_in_view() {
    read_right_to_left();
    let (content, items) = row(6);
    for later in &items[2..] {
        set_display(*later, false);
    }
    let (area, _) = area(content);
    let _tree = mounted(area);

    for later in &items[2..] {
        set_display(*later, true);
    }
    relayout_if_dirty();

    let first = shown(items[0]);
    assert_eq!(
        first.x + first.width,
        VIEW.0,
        "items added at the row's end run on past the left edge, and the view stays at its start"
    );
    assert!(out_of_view(items[5]));
}

#[test]
fn right_to_left_the_vertical_bar_runs_along_the_left_edge() {
    read_right_to_left();
    let content = Container::new(LayoutStyle::new().flex_column(), vec![item(1000.0)]).unwrap();
    let (area, _) = area(content);
    area.core.bars_up();
    let mut tree = mounted(area);

    let lane = ScrollbarStyle::default().width;
    let drawn = bars(&tree);
    assert_eq!(drawn.len(), 1, "one bar, down: {drawn:?}");
    assert!(
        drawn[0].x + drawn[0].width <= lane,
        "in the lane along the left edge: {:?}",
        drawn[0]
    );

    assert_ne!(
        tree.on_event(&press_at(VIEW.0 - 2.0, 20.0)),
        EventResult::Handled,
        "the right edge is the content's"
    );
    assert_eq!(
        tree.on_event(&press_at(2.0, 20.0)),
        EventResult::Handled,
        "the bar is taken hold of where it is drawn"
    );
    tree.on_event(&moved_to(2.0, 80.0));
    assert!(
        bars(&tree)[0].y > drawn[0].y,
        "and dragging it scrolls down"
    );
}

#[test]
fn right_to_left_the_bar_across_opens_at_the_right() {
    read_right_to_left();
    let (content, _) = row(10);
    let (area, _) = area(content);
    area.core.bars_up();
    let tree = mounted(area);

    let drawn = bars(&tree);
    assert_eq!(drawn.len(), 1, "one bar, across: {drawn:?}");
    assert_eq!(
        drawn[0].x + drawn[0].width,
        VIEW.0,
        "its thumb stands where the row starts"
    );
}

#[test]
fn right_to_left_a_reserved_bar_takes_its_lane_from_the_left_of_the_content() {
    read_right_to_left();
    let column = Container::new(LayoutStyle::new().flex_column(), vec![item(1000.0)]).unwrap();
    let column_node = column.layout_node();
    let (area, _) = area(column);
    let _tree = mounted(area.reserve_bar());
    relayout_if_dirty();

    let at = shown(column_node);
    assert_eq!(
        (at.x, at.x + at.width),
        (ScrollbarStyle::default().width, VIEW.0),
        "the content keeps the right edge and leaves the bar the left one"
    );
}

#[test]
fn right_to_left_a_vertical_wheel_on_a_strip_moves_it_on_toward_its_end() {
    read_right_to_left();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let mut tree = mounted(area.wheel_scrolls_sideways());

    let before = shown(items[0]).x;
    assert_eq!(tree.on_event(&wheel(0.0, -40.0)), EventResult::Handled);
    assert!(
        shown(items[0]).x > before,
        "turning the wheel toward the reader brings in what comes next, from the left"
    );
}

#[test]
fn right_to_left_an_item_brought_into_view_and_the_way_back_to_the_start() {
    read_right_to_left();
    let (content, items) = row(5);
    let (area, viewport) = area(content);
    let _tree = mounted(area);

    viewport.reveal(items[3], 0.0);
    assert!(wholly_in_view(items[3]), "the item asked for shows");
    assert!(out_of_view(items[0]));

    viewport.scroll_to_top();
    assert!(
        wholly_in_view(items[0]),
        "and the start is at the right edge again"
    );
}

#[test]
fn right_to_left_an_item_arrived_at_shows_from_its_start() {
    read_right_to_left();
    let wide = Container::new(
        LayoutStyle::new()
            .width(500.0)
            .height(40.0)
            .flex_shrink(0.0),
        vec![],
    )
    .unwrap();
    let wide_node = wide.layout_node();
    let items: Vec<Box<dyn LayoutItem>> = vec![item(40.0), item(40.0), item(40.0), box_item(wide)];
    let (area, viewport) = area(Container::new(LayoutStyle::new().flex_row(), items).unwrap());
    let _tree = mounted(area);

    viewport.reveal_at_start(wide_node);
    let at = shown(wide_node);
    assert_eq!(
        at.x + at.width,
        VIEW.0,
        "a place wider than the view is shown from its right edge, where it starts"
    );
}

#[test]
fn right_to_left_progress_across_runs_from_the_start_at_the_right_to_the_end_at_the_left() {
    read_right_to_left();
    let (content, _) = row(5);
    let (area, viewport) = area(content);
    let mut tree = mounted(area);

    assert_eq!(viewport.progress(crate::Axis::Horizontal), 0.0);
    tree.on_event(&wheel(100.0, 0.0));
    assert_eq!(viewport.progress(crate::Axis::Horizontal), 0.5);
    tree.on_event(&wheel(5000.0, 0.0));
    assert_eq!(viewport.progress(crate::Axis::Horizontal), 1.0);
}

fn read_left_to_right() {
    reset_layout_runtime();
    focus::clear();
    set_direction(Direction::Ltr);
}

/// The direction the surface reads in turns to `direction` while the area is shown, and the next frame lays it out.
fn flip_to(direction: Direction) {
    set_direction(direction);
    relayout_if_dirty();
}

/// How far the item `node` stands from the edge its row starts at, read in `direction`.
fn from_start(node: NodeId, direction: Direction) -> f32 {
    let at = shown(node);
    match direction {
        Direction::Ltr => at.x,
        Direction::Rtl => VIEW.0 - (at.x + at.width),
    }
}

#[test]
fn a_row_shown_at_its_start_stays_at_its_start_when_its_direction_flips() {
    read_left_to_right();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let _tree = mounted(area);

    flip_to(Direction::Rtl);
    assert_eq!(
        from_start(items[0], Direction::Rtl),
        0.0,
        "its first item stands against the right edge, where the row now starts"
    );
    assert!(out_of_view(items[4]));

    flip_to(Direction::Ltr);
    assert_eq!(
        from_start(items[0], Direction::Ltr),
        0.0,
        "and against the left once back"
    );
}

#[test]
fn a_scrolled_row_stays_as_far_from_its_start_when_its_direction_flips() {
    read_left_to_right();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let mut tree = mounted(area);
    tree.on_event(&wheel(-ITEM, 0.0));
    assert_eq!(
        from_start(items[1], Direction::Ltr),
        0.0,
        "scrolled one item in"
    );

    flip_to(Direction::Rtl);
    assert_eq!(
        from_start(items[1], Direction::Rtl),
        0.0,
        "still one item in from the start, now the right edge"
    );
    assert!(out_of_view(items[0]));

    flip_to(Direction::Ltr);
    assert_eq!(
        from_start(items[1], Direction::Ltr),
        0.0,
        "and from the left once back"
    );
}

#[test]
fn a_row_flipped_twice_before_it_is_laid_out_again_stays_where_it_was() {
    read_left_to_right();
    let (content, items) = row(5);
    let (area, _) = area(content);
    let mut tree = mounted(area);
    tree.on_event(&wheel(-ITEM, 0.0));

    set_direction(Direction::Rtl);
    flip_to(Direction::Ltr);
    assert_eq!(from_start(items[1], Direction::Ltr), 0.0);
}

#[test]
fn a_column_keeps_its_place_down_the_view_when_its_direction_flips() {
    read_left_to_right();
    let items: Vec<Box<dyn LayoutItem>> = (0..10).map(|_| item(ITEM)).collect();
    let nodes: Vec<NodeId> = items.iter().map(|item| item.layout_node()).collect();
    let (area, _) = area(Container::new(LayoutStyle::new().flex_column(), items).unwrap());
    let mut tree = mounted(area);
    tree.on_event(&wheel(0.0, -2.0 * ITEM));
    assert_eq!(shown(nodes[2]).y, 0.0);

    flip_to(Direction::Rtl);
    assert_eq!(shown(nodes[2]).y, 0.0, "a flip moves nothing down the view");
}

#[test]
fn a_document_is_asked_to_keep_a_scrolled_row_as_far_from_its_start_when_its_direction_flips() {
    let capture = ui_tree::set_element_capture(true);
    read_left_to_right();
    let (content, _) = row(5);
    let (area, viewport) = area(content);
    let mut tree = mounted(area);
    tree.on_event(&Event::BoxScrolled {
        box_id: renderer_core::ElementId(viewport.area().into()),
        x: ITEM,
        y: 0.0,
    });
    relayout_if_dirty();

    flip_to(Direction::Rtl);
    let asked = tree.commands().iter().find_map(|command| match command {
        DrawCommand::PushElement { element } => Some(element.scroll_to),
        _ => None,
    });
    ui_tree::set_element_capture(capture);
    assert_eq!(
        asked,
        Some(Some(renderer_core::ScrollTo::at(-ITEM, 0.0))),
        "the document's own scroll is counted from its start, falling below zero right to left"
    );
}

/// A margin declared on the start side keeps clear the side the scroll itself reads from, and follows a direction only a box around it says.
#[test]
fn an_arrival_margin_on_the_start_side_is_on_the_side_the_scroll_reads_from() {
    read_right_to_left();
    let (content, _) = row(5);
    let (area, viewport) = area(content);
    let area = area.arrival_margin(|| crate::logical_insets(0.0, 0.0, 0.0, 0.0, Some(20.0), None));
    let island = Container::new(LayoutStyle::new(), vec![box_item(area)])
        .unwrap()
        .dir(Direction::Ltr);
    compute_layout(
        island.layout_node(),
        AvailableSpace::Definite(VIEW.0),
        AvailableSpace::Definite(VIEW.1),
    )
    .unwrap();
    relayout_if_dirty();
    let margin = viewport.arrival_margin();
    set_direction(Direction::Ltr);
    assert_eq!((margin.left, margin.right), (20.0, 0.0));
}
