use super::*;

const PLACES: [f32; 3] = [0.0, 100.0, 300.0];

fn throw() -> f32 {
    use_theme_tokens().motion_swipe_speed()
}

#[test]
fn let_go_slowly_it_lands_at_the_nearest_place() {
    assert_eq!(snap_landing(&PLACES, 40.0, 0.0), Some(Landing::Dropped(0)));
    assert_eq!(
        snap_landing(&PLACES, 60.0, throw() - 1.0),
        Some(Landing::Dropped(1))
    );
    assert_eq!(
        snap_landing(&PLACES, 260.0, -(throw() - 1.0)),
        Some(Landing::Dropped(2))
    );
}

#[test]
fn thrown_it_goes_on_to_the_next_place_the_way_it_went_however_short_the_move() {
    assert_eq!(
        snap_landing(&PLACES, 10.0, throw()),
        Some(Landing::Thrown(Some(1)))
    );
    assert_eq!(
        snap_landing(&PLACES, 290.0, -throw()),
        Some(Landing::Thrown(Some(1)))
    );
}

#[test]
fn thrown_from_a_place_it_leaves_that_place() {
    assert_eq!(
        snap_landing(&PLACES, 100.0, throw()),
        Some(Landing::Thrown(Some(2)))
    );
    assert_eq!(
        snap_landing(&PLACES, 100.0, -throw()),
        Some(Landing::Thrown(Some(0)))
    );
}

#[test]
fn thrown_past_the_furthest_place_that_way_it_has_none_to_land_at() {
    assert_eq!(
        snap_landing(&PLACES, 300.0, throw()),
        Some(Landing::Thrown(None))
    );
    assert_eq!(
        snap_landing(&PLACES, 0.0, -throw()),
        Some(Landing::Thrown(None))
    );
}

#[test]
fn with_no_places_there_is_nowhere_to_land() {
    assert_eq!(snap_landing(&[], 10.0, 0.0), None);
}
