use super::*;

#[test]
fn a_control_set_in_is_rounded_by_the_frame_s_radius_less_the_space_between_them() {
    let frame = FramedContext::new(|| 10.0, |height| (32.0 - height) / 2.0);
    assert_eq!(frame.concentric(24.0), 6.0);
    assert_eq!(frame.concentric(32.0), 10.0);
}

#[test]
fn a_control_set_further_in_than_the_frame_is_round_is_square() {
    let frame = FramedContext::new(|| 4.0, |height| (32.0 - height) / 2.0);
    assert_eq!(frame.concentric(16.0), 0.0);
}

#[test]
fn the_radius_follows_the_frame_s_as_it_changes() {
    let radius = telar::signal(10.0);
    let frame = FramedContext::new(move || radius.get(), |_| 4.0);
    assert_eq!(frame.concentric(24.0), 6.0);
    radius.set(12.0);
    assert_eq!(frame.concentric(24.0), 8.0);
}

#[test]
fn a_control_set_in_a_pill_is_a_pill() {
    let frame = FramedContext::new(|| telar::BorderRadius::FULL, |height| (32.0 - height) / 2.0);
    assert_eq!(frame.concentric(24.0), 12.0);
    assert_eq!(frame.concentric(20.0), 10.0);
}

#[test]
fn a_radius_rounder_than_the_frame_allows_is_taken_as_the_frame_paints_it() {
    let frame = FramedContext::new(|| 40.0, |height| (32.0 - height) / 2.0);
    assert_eq!(frame.concentric(24.0), 12.0);
}
