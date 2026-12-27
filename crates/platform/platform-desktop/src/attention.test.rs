use winit::dpi::PhysicalSize;

use super::*;

type Tracker = AttentionTracker<&'static str>;

fn focused(tracker: &mut Tracker, window: &'static str, is_focused: bool) {
    tracker.hear(window, &WindowEvent::Focused(is_focused));
}

#[test]
fn two_windows_that_trade_the_keyboard_within_a_turn_leave_nobody_waiting() {
    let mut tracker = Tracker::default();
    focused(&mut tracker, "main", true);
    focused(&mut tracker, "tools", false);
    assert_eq!(tracker.settle(), None, "it starts with somebody there");

    focused(&mut tracker, "main", false);
    focused(&mut tracker, "tools", true);
    assert_eq!(tracker.settle(), None);

    focused(&mut tracker, "tools", false);
    assert_eq!(tracker.settle(), Some(AppAttention::Visible));
    focused(&mut tracker, "main", true);
    assert_eq!(tracker.settle(), Some(AppAttention::Focused));
}

#[test]
fn an_application_is_hidden_once_every_window_of_it_is() {
    let mut tracker = Tracker::default();
    for window in ["main", "tools"] {
        focused(&mut tracker, window, false);
    }
    assert_eq!(tracker.settle(), Some(AppAttention::Visible));

    tracker.hear("main", &WindowEvent::Occluded(true));
    assert_eq!(tracker.settle(), None, "the other can still be seen");
    tracker.hear("tools", &WindowEvent::Resized(PhysicalSize::new(0, 0)));
    assert_eq!(tracker.settle(), Some(AppAttention::Hidden));

    tracker.hear("tools", &WindowEvent::Resized(PhysicalSize::new(300, 200)));
    assert_eq!(tracker.settle(), Some(AppAttention::Visible));
}

#[test]
fn a_hidden_window_that_closes_leaves_what_the_others_say() {
    let mut tracker = Tracker::default();
    focused(&mut tracker, "main", false);
    tracker.hear("tools", &WindowEvent::Occluded(true));
    tracker.settle();
    tracker.hear("main", &WindowEvent::Occluded(true));
    assert_eq!(tracker.settle(), Some(AppAttention::Hidden));

    tracker.hear("main", &WindowEvent::Occluded(false));
    tracker.forget(&"tools");
    assert_eq!(tracker.settle(), Some(AppAttention::Visible));
    tracker.forget(&"main");
    assert_eq!(tracker.settle(), None, "nothing is left to say otherwise");
}

#[test]
fn a_window_system_that_tells_no_window_of_its_focus_has_somebody_there() {
    let mut tracker = Tracker::default();
    tracker.hear("main", &WindowEvent::Resized(PhysicalSize::new(300, 200)));
    assert_eq!(tracker.settle(), None);
    assert_eq!(tracker.settled(), AppAttention::Focused);
}
