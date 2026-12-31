use super::*;

/// How far a view 200 long goes down content `range` longer than it.
fn scrolling(range: f32) -> crate::scroll_area::Travel {
    let view = geometry_core::Rect::new(0.0, 0.0, 200.0, 200.0);
    let content = geometry_core::Rect::new(0.0, 0.0, 200.0, 200.0 + range);
    crate::scroll_area::travels(view, content, i18n_core::Direction::Ltr).1
}

/// How fast a view 200 long, scrolled `offset` down content 300 longer, scrolls with the pointer that far from its top and its bottom.
fn held(from_edges: (f32, f32), offset: f32) -> f32 {
    ScrollEdge::Inside.speed(from_edges, 200.0, offset, scrolling(300.0))
}

#[test]
fn a_scroll_area_scrolls_faster_the_nearer_the_pointer_is_to_its_edge() {
    let far = held((190.0, 10.0), 0.0);
    let near = held((198.0, 2.0), 0.0);
    assert!(near > far && far > 0.0, "{near} {far}");
    assert!(held((2.0, 198.0), 50.0) < 0.0, "back up near the top");
    assert_eq!(held((100.0, 100.0), 50.0), 0.0, "away from both edges");
}

#[test]
fn a_scroll_area_already_at_the_end_it_is_held_against_stays_put() {
    assert_eq!(held((198.0, 2.0), 300.0), 0.0);
    assert_eq!(held((2.0, 198.0), 0.0), 0.0);
}

#[test]
fn a_mouse_scrolls_only_from_the_edge_on_and_faster_the_farther_past_it() {
    let past = |by: f32| ScrollEdge::Past.speed((200.0 + by, -by), 200.0, 0.0, scrolling(300.0));
    assert_eq!(
        past(-10.0),
        0.0,
        "the last row in view is pointed at as it is"
    );
    assert!(
        past(0.0) > 0.0,
        "the edge of the screen is as far as a mouse goes"
    );
    assert!(past(30.0) > past(5.0));
}
