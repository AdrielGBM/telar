use super::*;

/// A document reports a wheel turned toward the person as the content moving up, in pixels, lines or pages: each is the gesture down in the unit the device reported, and a page a screenful of lines.
#[test]
fn a_document_s_wheel_is_the_gesture_in_the_unit_the_device_reported() {
    assert_eq!(
        ScrollDelta::of_document_wheel(0.0, 40.0, 0),
        ScrollDelta::Pixels { x: 0.0, y: -40.0 }
    );
    assert_eq!(
        ScrollDelta::of_document_wheel(-3.0, 0.0, 1),
        ScrollDelta::Lines { x: 3.0, y: 0.0 }
    );
    assert_eq!(
        ScrollDelta::of_document_wheel(0.0, 1.0, 2).pixels(),
        (0.0, -400.0)
    );
}

#[test]
fn a_notch_of_a_wheel_scrolls_the_pixels_a_notch_is_said_to() {
    let notch = ScrollDelta::NOTCH_PIXELS;
    assert_eq!(ScrollDelta::of_notches(0.0, 1.0).pixels(), (0.0, notch));
    assert_eq!(
        ScrollDelta::of_notches(-2.0, 0.5).pixels(),
        (-2.0 * notch, 0.5 * notch)
    );
}

#[test]
fn a_reported_count_of_no_press_is_none_and_one_past_the_last_is_the_last() {
    assert_eq!(PressCount::from_reported(0), None);
    assert_eq!(PressCount::from_reported(-1), None);
    assert_eq!(PressCount::from_reported(2), Some(PressCount::TWO));
    assert_eq!(PressCount::from_reported(4000), PressCount::new(u8::MAX));
}
