use std::time::Duration;

use geometry_core::Rect;
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle, NodeId};
use platform_core::{Event, Key, ModifiersState, NamedKey, PointerButton, PointerSource};

use super::*;
use crate::container::Container;
use crate::context::{
    compute_layout, relayout_if_dirty, reset_layout_runtime, set_direction, set_display,
};
use crate::input_region::visible_rect;
use crate::layout_item::{LayoutItem, box_item};
use crate::snap::{Snap, SnapAlign};
use crate::test_support::tick_at;

const VIEW: (f32, f32) = (300.0, 200.0);
const ITEM: f32 = 120.0;

fn item(width: f32) -> Box<dyn LayoutItem> {
    box_item(
        Container::new(
            LayoutStyle::new()
                .width(width)
                .height(40.0)
                .flex_shrink(0.0),
            vec![],
        )
        .unwrap(),
    )
}

/// A row of items `widths` wide, and their nodes in reading order.
fn row_of(widths: &[f32]) -> (Container, Vec<NodeId>) {
    let items: Vec<Box<dyn LayoutItem>> = widths.iter().map(|width| item(*width)).collect();
    let nodes = items.iter().map(|item| item.layout_node()).collect();
    (
        Container::new(LayoutStyle::new().flex_row(), items).unwrap(),
        nodes,
    )
}

/// A row of `count` items, each [`ITEM`] wide.
fn row(count: usize) -> (Container, Vec<NodeId>) {
    row_of(&vec![ITEM; count])
}

fn across(align: SnapAlign) -> Snap {
    Snap::new(crate::Axis::Horizontal, align)
}

fn area(content: Container, snap: Snap) -> (LayoutScrollArea, ScrollViewport) {
    let mut viewport = None;
    let area =
        LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW.0).height(VIEW.1), |handed| {
            viewport = Some(handed);
            Ok(box_item(content))
        })
        .unwrap()
        .snap(snap);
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

fn fresh() {
    reset_layout_runtime();
    focus::clear();
}

fn shown(node: NodeId) -> Rect {
    visible_rect(node).expect("laid out")
}

/// Where `node` starts in the view, left to right.
fn start_of(node: NodeId) -> f32 {
    shown(node).x
}

/// The frames a runner draws over most of a second, every animation ticked to each.
fn settle() {
    let start = reactive_core::thread_clock_now();
    for frame in 1..=40 {
        tick_at(start + Duration::from_millis(16 * frame));
        relayout_if_dirty();
    }
}

#[derive(Clone, Copy)]
enum Pace {
    /// 10 px every 50 ms: 200 px a second.
    Slow,
    /// 10 px every 8 ms: 1250 px a second.
    Quick,
    /// 30 px every 8 ms: 3750 px a second.
    Hurled,
    /// 4 px every 50 ms: 80 px a second, too slow to carry on once let go.
    Crawl,
}

/// A finger on the view drawn `by` px toward the end of a left-to-right row, at `pace`, and lifted.
fn drag(tree: &mut ui_tree::ComponentList, by: f32, pace: Pace) {
    let (step, every) = match pace {
        Pace::Slow => (10.0, 50),
        Pace::Quick => (10.0, 8),
        Pace::Hurled => (30.0, 8),
        Pace::Crawl => (4.0, 50),
    };
    let touch = PointerSource::Touch { id: 1 };
    tree.on_event(&Event::PointerPressed {
        x: 150.0,
        y: 20.0,
        button: PointerButton::Primary,
        source: touch.clone(),
        count: None,
    });
    let steps = (by.abs() / step).round() as usize;
    for _ in 0..steps {
        reactive_core::advance_clock(Duration::from_millis(every));
        tree.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels {
                x: -step * by.signum(),
                y: 0.0,
            },
            x: 150.0,
            y: 20.0,
            delivery: Delivery::Direct,
        });
    }
    tree.on_event(&Event::PointerReleased {
        x: 150.0,
        y: 20.0,
        button: PointerButton::Primary,
        source: touch,
        delivery: Delivery::Direct,
    });
    relayout_if_dirty();
}

fn wheel(delta: ScrollDelta) -> Event {
    Event::Scrolled {
        delta,
        x: 150.0,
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

#[test]
fn a_row_that_snaps_has_a_point_for_each_item_its_last_ones_sharing_the_end() {
    fresh();
    let (content, items) = row(6);
    let count = signal(0);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let _tree = mounted(area.snap_count(count));
    assert_eq!(
        viewport.snap_count(),
        5,
        "each of the first four items starts the view, and the last two fit in it together"
    );
    assert_eq!(
        count.get(),
        5,
        "and the count is written where it was asked"
    );
    assert_eq!(viewport.snapped(), 0);
    assert_eq!(start_of(items[0]), 0.0);
}

#[test]
fn a_slow_drag_let_go_comes_to_rest_at_the_nearest_point() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    drag(&mut tree, 100.0, Pace::Slow);
    settle();
    assert_eq!(
        start_of(items[1]),
        0.0,
        "nearer the second item than the first"
    );
    assert_eq!(viewport.snapped(), 1);

    drag(&mut tree, 40.0, Pace::Slow);
    settle();
    assert_eq!(
        start_of(items[1]),
        0.0,
        "still nearer the second than the third"
    );
    assert_eq!(viewport.snapped(), 1);
}

#[test]
fn a_quick_flick_carries_it_on_to_the_next_point_however_short() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    drag(&mut tree, 20.0, Pace::Quick);
    settle();
    assert_eq!(start_of(items[1]), 0.0, "on to the next item");
    assert_eq!(viewport.snapped(), 1);

    drag(&mut tree, -20.0, Pace::Quick);
    settle();
    assert_eq!(start_of(items[0]), 0.0, "and back the other way");
    assert_eq!(viewport.snapped(), 0);
}

#[test]
fn however_fast_a_fling_moves_one_point() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    drag(&mut tree, 60.0, Pace::Hurled);
    settle();
    assert_eq!(start_of(items[1]), 0.0);
    assert_eq!(viewport.snapped(), 1);
}

#[test]
fn asked_to_a_fling_carries_it_past_as_many_points_as_its_speed_takes_it() {
    fresh();
    let (content, items) = row(30);
    let (area, viewport) = area(content, across(SnapAlign::Start).several());
    let mut tree = mounted(area);

    drag(&mut tree, 60.0, Pace::Hurled);
    settle();
    let at = viewport.snapped();
    assert!(at > 1, "past the next point: {at}");
    assert_eq!(
        start_of(items[at]),
        0.0,
        "and at rest at the one it reached"
    );
}

#[test]
fn a_notch_of_the_wheel_goes_to_the_next_point_the_way_it_turns() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    tree.on_event(&wheel(ScrollDelta::Lines { x: -1.0, y: 0.0 }));
    settle();
    assert_eq!(
        start_of(items[1]),
        0.0,
        "a notch is shorter than an item, and goes all the way to the next"
    );
    tree.on_event(&wheel(ScrollDelta::Lines { x: -1.0, y: 0.0 }));
    tree.on_event(&wheel(ScrollDelta::Lines { x: -1.0, y: 0.0 }));
    settle();
    assert_eq!(
        start_of(items[3]),
        0.0,
        "two notches in a row, two items on"
    );
    tree.on_event(&wheel(ScrollDelta::Lines { x: 1.0, y: 0.0 }));
    settle();
    assert_eq!(start_of(items[2]), 0.0, "and turned back, one item back");
    assert_eq!(viewport.snapped(), 2);
}

#[test]
fn a_touchpad_comes_to_rest_at_the_nearest_point_once_it_stops() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    for _ in 0..5 {
        reactive_core::advance_clock(Duration::from_millis(50));
        tree.on_event(&wheel(ScrollDelta::Pixels { x: -20.0, y: 0.0 }));
    }
    reactive_core::advance_clock(Duration::from_millis(200));
    reactive_core::fire_timers();
    settle();
    assert_eq!(start_of(items[1]), 0.0);
    assert_eq!(viewport.snapped(), 1);
}

#[test]
fn fingers_lifted_off_a_touchpad_come_to_rest_at_a_point() {
    fresh();
    let (content, items) = row(6);
    let (area, _) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    for _ in 0..14 {
        reactive_core::advance_clock(Duration::from_millis(50));
        tree.on_event(&wheel(ScrollDelta::Pixels { x: -20.0, y: 0.0 }));
    }
    tree.on_event(&Event::ScrollEnded { x: 150.0, y: 20.0 });
    settle();
    assert_eq!(
        start_of(items[2]),
        0.0,
        "280 px along is nearest the third item"
    );
}

#[test]
fn the_side_arrows_go_from_point_to_point() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);
    focus::focus_next();

    tree.on_event(&key(NamedKey::ArrowRight));
    relayout_if_dirty();
    assert_eq!(start_of(items[1]), 0.0);
    tree.on_event(&key(NamedKey::ArrowRight));
    relayout_if_dirty();
    assert_eq!(start_of(items[2]), 0.0);
    tree.on_event(&key(NamedKey::ArrowLeft));
    relayout_if_dirty();
    assert_eq!(start_of(items[1]), 0.0);
    assert_eq!(viewport.snapped(), 1);
}

#[test]
fn each_item_can_come_to_rest_at_the_middle_of_the_view() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Center));
    let _tree = mounted(area);

    viewport.snap_to(2);
    settle();
    let third = shown(items[2]);
    assert_eq!(third.x + third.width / 2.0, VIEW.0 / 2.0);
    assert_eq!(viewport.snapped(), 2);
}

#[test]
fn each_item_can_come_to_rest_at_the_end_of_the_view() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::End));
    let _tree = mounted(area);

    assert_eq!(
        viewport.snap_count(),
        5,
        "the first two items end in the view together, at its start"
    );
    viewport.snap_to(2);
    settle();
    let fourth = shown(items[3]);
    assert_eq!(fourth.x + fourth.width, VIEW.0);
}

#[test]
fn right_to_left_the_points_run_from_the_right_edge() {
    fresh();
    set_direction(Direction::Rtl);
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);
    let starts_at = |node: NodeId| shown(node).x + shown(node).width;
    assert_eq!(
        starts_at(items[0]),
        VIEW.0,
        "the first item starts at the right edge"
    );

    drag(&mut tree, -100.0, Pace::Slow);
    settle();
    assert_eq!(
        starts_at(items[1]),
        VIEW.0,
        "a drag toward the row's end rests at the next item's start"
    );
    assert_eq!(viewport.snapped(), 1);

    viewport.snap_to(3);
    settle();
    assert_eq!(starts_at(items[3]), VIEW.0);
}

#[test]
fn near_a_point_it_comes_to_rest_there_and_far_from_any_where_it_stops() {
    fresh();
    let (content, items) = row_of(&[280.0; 4]);
    let (area, viewport) = area(content, across(SnapAlign::Start).near());
    let mut tree = mounted(area);

    drag(&mut tree, 140.0, Pace::Crawl);
    settle();
    assert_eq!(
        start_of(items[0]),
        -140.0,
        "halfway between two items it stays where it was let go"
    );

    drag(&mut tree, 110.0, Pace::Crawl);
    settle();
    assert_eq!(
        start_of(items[1]),
        0.0,
        "30 px short of the second item it comes to rest there"
    );
    assert_eq!(viewport.snapped(), 1);
}

#[test]
fn an_item_longer_than_the_view_lets_it_rest_anywhere_the_item_fills_the_view() {
    fresh();
    let (content, items) = row_of(&[ITEM, 600.0, ITEM]);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    drag(&mut tree, 300.0, Pace::Crawl);
    settle();
    assert_eq!(
        start_of(items[1]),
        -180.0,
        "the long item fills the view, and the view stays"
    );
    assert_eq!(viewport.snapped(), 1);
}

#[test]
fn a_change_of_layout_leaves_the_view_at_the_item_it_rested_at() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let _tree = mounted(area);
    viewport.snap_to(3);
    settle();

    set_display(items[0], false);
    relayout_if_dirty();
    assert_eq!(
        start_of(items[3]),
        0.0,
        "the fourth item still starts the view"
    );
    assert_eq!(viewport.snapped(), 2, "now the third point");
}

#[test]
fn a_change_of_layout_on_the_way_to_a_point_carries_the_view_on_to_its_item() {
    fresh();
    let (content, items) = row(8);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let _tree = mounted(area);
    viewport.snap_to(3);
    let start = reactive_core::thread_clock_now();
    for frame in 1..=4 {
        tick_at(start + Duration::from_millis(16 * frame));
        relayout_if_dirty();
    }
    let before = start_of(items[3]);
    assert!(before > 0.0 && before < 3.0 * ITEM, "on its way: {before}");

    set_display(items[0], false);
    relayout_if_dirty();
    assert_eq!(
        start_of(items[3]),
        before,
        "the fourth item stays where it was on the screen, the content moved under the view"
    );
    let shortly = reactive_core::thread_clock_now();
    tick_at(shortly + Duration::from_millis(16));
    relayout_if_dirty();
    assert!(
        start_of(items[3]) < before && start_of(items[3]) > 0.0,
        "and carries on toward the start of the view rather than jumping there: {}",
        start_of(items[3])
    );
    settle();
    assert_eq!(start_of(items[3]), 0.0, "where it comes to rest");
    assert_eq!(viewport.snapped(), 2, "now the third point");
}

#[test]
fn the_point_it_rests_at_is_bound_both_ways() {
    fresh();
    let (content, items) = row(6);
    let at = signal(0);
    let (area, _) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area.snapped(at));

    drag(&mut tree, 20.0, Pace::Quick);
    settle();
    assert_eq!(at.get(), 1, "coming to rest writes the point");

    at.set(3);
    settle();
    assert_eq!(
        start_of(items[3]),
        0.0,
        "and a point written there is gone to"
    );
}

#[test]
fn a_point_asked_for_before_it_is_laid_out_is_where_it_opens() {
    fresh();
    let (content, items) = row(6);
    let at = signal(2);
    let (area, _) = area(content, across(SnapAlign::Start));
    let _tree = mounted(area.snapped(at));
    assert_eq!(start_of(items[2]), 0.0);
    assert_eq!(at.get(), 2);
}

#[test]
fn under_reduced_motion_it_comes_to_rest_at_once() {
    fresh();
    motion_core::set_scale(0.0);
    let (content, items) = row(6);
    let (area, _) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);

    drag(&mut tree, 100.0, Pace::Slow);
    assert_eq!(start_of(items[1]), 0.0, "there with no frame drawn");
    motion_core::set_scale(1.0);
}

#[test]
fn a_tap_leaves_the_view_where_it_was_put() {
    fresh();
    let (content, items) = row(6);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let mut tree = mounted(area);
    viewport.scroll_to(50.0, 0.0);
    relayout_if_dirty();

    drag(&mut tree, 0.0, Pace::Slow);
    settle();
    assert_eq!(start_of(items[0]), -50.0);
}

#[test]
fn down_a_column_the_paging_keys_home_and_end_land_on_points() {
    fresh();
    let rows: Vec<Box<dyn LayoutItem>> = (0..10)
        .map(|_| {
            box_item(
                Container::new(LayoutStyle::new().height(70.0).flex_shrink(0.0), vec![]).unwrap(),
            )
        })
        .collect();
    let nodes: Vec<NodeId> = rows.iter().map(|row| row.layout_node()).collect();
    let column = Container::new(LayoutStyle::new().flex_column(), rows).unwrap();
    let (area, viewport) = area(column, Snap::new(crate::Axis::Vertical, SnapAlign::Start));
    let mut tree = mounted(area);
    focus::focus_next();

    tree.on_event(&key(NamedKey::PageDown));
    relayout_if_dirty();
    let at = viewport.snapped();
    assert_eq!(shown(nodes[at]).y, 0.0, "a page down rests at a row's top");
    assert!(at >= 2, "about a view further on: {at}");
    tree.on_event(&key(NamedKey::End));
    relayout_if_dirty();
    assert_eq!(
        viewport.snapped(),
        viewport.snap_count() - 1,
        "End rests at the last point"
    );
    tree.on_event(&key(NamedKey::Home));
    relayout_if_dirty();
    assert_eq!(shown(nodes[0]).y, 0.0, "and Home at the first");
}

#[test]
fn a_point_for_every_few_items_lets_the_view_rest_only_at_the_first_of_each_run() {
    fresh();
    let (content, items) = row(7);
    let count = signal(0);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let every = signal(2);
    let mut tree = mounted(area.snap_every(move || every.get()).snap_count(count));
    assert_eq!(
        count.get(),
        4,
        "at the first, the third, the fifth and the seventh item, which ends the row"
    );

    drag(&mut tree, 20.0, Pace::Quick);
    settle();
    assert_eq!(start_of(items[2]), 0.0, "a flick goes on a whole run");
    assert_eq!(viewport.snapped(), 1);

    drag(&mut tree, 100.0, Pace::Slow);
    settle();
    assert_eq!(
        start_of(items[2]),
        0.0,
        "a slow drag nearer the next item than this one still comes back to this run's first"
    );

    every.set(3);
    relayout_if_dirty();
    assert_eq!(
        count.get(),
        3,
        "a run of three items to each point once it asks for three"
    );
}

#[test]
fn an_item_with_no_length_is_no_place_to_rest_and_a_point_asked_for_waits_for_the_items_to_have_one()
 {
    fresh();
    let (content, items) = row_of(&[0.0, 0.0, 0.0, 0.0]);
    let count = signal(0);
    let at = signal(2);
    let (area, viewport) = area(content, across(SnapAlign::Start));
    let _tree = mounted(area.snapped(at).snap_count(count));
    assert_eq!(
        count.get(),
        0,
        "items that are not laid out along the row yet show nothing to rest at"
    );
    assert_eq!(
        at.get(),
        2,
        "and the point asked for is still the one asked for"
    );

    for item in &items {
        layout_reactive::set_layout_style(
            *item,
            LayoutStyle::new().width(ITEM).height(40.0).flex_shrink(0.0),
        )
        .unwrap();
    }
    relayout_if_dirty();
    assert_eq!(count.get(), 3);
    assert_eq!(viewport.snapped(), 2);
    assert_eq!(
        start_of(items[2]),
        60.0,
        "the third item as far toward the start as the row's end lets it"
    );
}
