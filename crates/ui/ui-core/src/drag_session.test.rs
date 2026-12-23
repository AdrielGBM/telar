use layout_core::LayoutStyle;

use super::*;
use crate::context::{new_leaf, reset_layout_runtime};

/// Three 40px rows stacked from the top of a 200px tall area.
fn rows() -> AreaLayout {
    AreaLayout {
        bounds: Rect::new(0.0, 0.0, 100.0, 200.0),
        items: (0..3)
            .map(|row| Rect::new(0.0, row as f32 * 40.0, 100.0, 40.0))
            .collect(),
    }
}

/// A vertical area over a box of its own, accepting what `accepts` says.
fn area(accepts: impl Fn(&(), DropPlace<usize>) -> bool + 'static) -> DropArea<()> {
    reset_layout_runtime();
    let (node, _) = new_leaf(LayoutStyle::new()).unwrap();
    DropArea::new(node, Axis::Vertical, accepts, |_, _| {})
}

fn at(area: &DropArea<()>, y: f32) -> Option<DropPlace<usize>> {
    place_at(area, &(), &rows(), (50.0, y), Direction::Ltr)
}

#[test]
fn over_an_item_that_takes_the_payload_its_middle_is_inside_and_its_edges_the_gaps() {
    let area = area(|_, _| true);
    assert_eq!(at(&area, 42.0), Some(DropPlace::Between(1)));
    assert_eq!(at(&area, 60.0), Some(DropPlace::Inside(1)));
    assert_eq!(at(&area, 78.0), Some(DropPlace::Between(2)));
}

#[test]
fn over_an_item_that_refuses_it_each_half_is_the_gap_on_its_side() {
    let area = area(|_, place| matches!(place, DropPlace::Between(_)));
    assert_eq!(at(&area, 55.0), Some(DropPlace::Between(1)));
    assert_eq!(at(&area, 65.0), Some(DropPlace::Between(2)));
}

#[test]
fn a_refused_gap_gives_way_to_the_item_beside_it_that_takes_the_payload() {
    let area = area(|_, place| matches!(place, DropPlace::Inside(_)));
    assert_eq!(at(&area, 42.0), Some(DropPlace::Inside(1)));
    assert_eq!(
        at(&area, 150.0),
        None,
        "past the items there is only the gap, and it is refused"
    );
}

#[test]
fn past_the_items_a_payload_lands_after_the_last() {
    let area = area(|_, _| true);
    assert_eq!(at(&area, 150.0), Some(DropPlace::Between(3)));
}

#[test]
fn an_area_with_no_items_takes_a_payload_into_its_one_gap() {
    let area = area(|_, _| true);
    let empty = AreaLayout {
        bounds: Rect::new(0.0, 0.0, 100.0, 40.0),
        items: Vec::new(),
    };
    assert_eq!(
        place_at(&area, &(), &empty, (50.0, 20.0), Direction::Ltr),
        Some(DropPlace::Between(0))
    );
}

/// Five 100x40 items in rows of three, 10 apart both ways, in a horizontal area that takes a payload only between them.
fn wrapped() -> (DropArea<()>, AreaLayout) {
    reset_layout_runtime();
    let (node, _) = new_leaf(LayoutStyle::new()).unwrap();
    let area = DropArea::new(
        node,
        Axis::Horizontal,
        |_, place| matches!(place, DropPlace::Between(_)),
        |_, _| {},
    );
    let layout = AreaLayout {
        bounds: Rect::new(0.0, 0.0, 320.0, 90.0),
        items: (0..5)
            .map(|i| Rect::new((i % 3) as f32 * 110.0, (i / 3) as f32 * 50.0, 100.0, 40.0))
            .collect(),
    };
    (area, layout)
}

#[test]
fn over_items_that_wrap_a_payload_lands_on_the_line_the_pointer_is_on() {
    let (area, layout) = wrapped();
    let at = |x, y| place_at(&area, &(), &layout, (x, y), Direction::Ltr);
    assert_eq!(at(20.0, 20.0), Some(DropPlace::Between(0)));
    assert_eq!(at(20.0, 70.0), Some(DropPlace::Between(3)));
    assert_eq!(at(130.0, 70.0), Some(DropPlace::Between(4)));
    assert_eq!(at(300.0, 70.0), Some(DropPlace::Between(5)));
    assert_eq!(at(300.0, 20.0), Some(DropPlace::Between(3)));
    assert_eq!(
        at(130.0, 45.0),
        Some(DropPlace::Between(1)),
        "between two lines is still the line above"
    );
}

#[test]
fn over_items_that_wrap_right_to_left_a_payload_lands_counted_from_the_right_end() {
    let (area, mut layout) = wrapped();
    for item in &mut layout.items {
        item.x = 320.0 - item.x - item.width;
    }
    let at = |x, y| place_at(&area, &(), &layout, (x, y), Direction::Rtl);
    assert_eq!(at(300.0, 20.0), Some(DropPlace::Between(0)));
    assert_eq!(at(240.0, 20.0), Some(DropPlace::Between(1)));
    assert_eq!(at(20.0, 20.0), Some(DropPlace::Between(3)));
    assert_eq!(at(300.0, 70.0), Some(DropPlace::Between(3)));
    assert_eq!(at(190.0, 70.0), Some(DropPlace::Between(4)));
    assert_eq!(at(20.0, 70.0), Some(DropPlace::Between(5)));
}

/// How far a view 200 long goes down content `range` longer than it.
fn scrolling(range: f32) -> crate::scroll_area::Travel {
    let view = geometry_core::Rect::new(0.0, 0.0, 200.0, 200.0);
    let content = geometry_core::Rect::new(0.0, 0.0, 200.0, 200.0 + range);
    crate::scroll_area::travels(view, content, i18n_core::Direction::Ltr).1
}

#[test]
fn a_scroll_area_scrolls_faster_the_nearer_the_pointer_is_to_its_edge() {
    let far = edge_speed(190.0, 10.0, 200.0, 0.0, scrolling(300.0));
    let near = edge_speed(198.0, 2.0, 200.0, 0.0, scrolling(300.0));
    assert!(near > far && far > 0.0, "{near} {far}");
    assert!(
        edge_speed(2.0, 198.0, 200.0, 50.0, scrolling(300.0)) < 0.0,
        "back up near the top"
    );
    assert_eq!(
        edge_speed(100.0, 100.0, 200.0, 50.0, scrolling(300.0)),
        0.0,
        "away from both edges"
    );
}

#[test]
fn a_scroll_area_already_at_the_end_it_is_held_against_stays_put() {
    assert_eq!(edge_speed(198.0, 2.0, 200.0, 300.0, scrolling(300.0)), 0.0);
    assert_eq!(edge_speed(2.0, 198.0, 200.0, 0.0, scrolling(300.0)), 0.0);
}

#[test]
fn a_place_counted_one_way_is_the_same_place_counted_another() {
    assert_eq!(
        DropPlace::Inside(2).map(|index| (7, index)),
        DropPlace::Inside((7, 2))
    );
    assert_eq!(*DropPlace::Between(4).at(), 4);
}
