use super::side_around;

#[test]
fn a_box_round_centered_content_leaves_whole_pixels_on_each_side() {
    assert_eq!(side_around(16.0, 1.5), 20.0);
    assert_eq!(side_around(12.0, 2.0), 16.0);
    assert_eq!(side_around(20.0, 0.25), 22.0);
}
