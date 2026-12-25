use super::*;
use motion_core::Tickable;
use std::time::Duration;

fn advance(fling: &Fling, from: Instant, steps: u32, step: Duration) -> Instant {
    let mut now = from;
    fling.tick(now, 1.0);
    for _ in 0..steps {
        now += step;
        fling.tick(now, 1.0);
    }
    now
}

#[test]
fn a_gesture_too_slow_to_mean_anything_carries_nothing() {
    let offset = reactive_core::signal(0.0);
    assert!(
        Fling::start(offset, 40.0, || (0.0, 1000.0)).is_none(),
        "a gesture below the threshold is not a fling"
    );
}

#[test]
fn a_gesture_against_the_edge_it_is_heading_for_carries_nothing() {
    let offset = reactive_core::signal(1000.0);
    assert!(
        Fling::start(offset, 900.0, || (0.0, 1000.0)).is_none(),
        "a fling into the far edge has nowhere to go"
    );
    let offset = reactive_core::signal(0.0);
    assert!(
        Fling::start(offset, -900.0, || (0.0, 1000.0)).is_none(),
        "and neither has one into the near edge"
    );
}

#[test]
fn what_was_moving_keeps_moving_and_slows_down() {
    let offset = reactive_core::signal(0.0);
    let fling = Fling::start(offset, 1200.0, || (0.0, 10_000.0)).expect("fast enough to carry");
    let start = reactive_core::thread_clock_now();
    let after_two = {
        advance(&fling, start, 2, Duration::from_millis(16));
        offset.peek()
    };
    assert!(after_two > 0.0, "it should have traveled: {after_two}");

    let now = advance(
        &fling,
        start + Duration::from_millis(32),
        8,
        Duration::from_millis(16),
    );
    let later = offset.peek();
    assert!(later > after_two, "it should still be traveling");

    let first = after_two;
    let second = later - after_two;
    assert!(second < first * 8.0, "it should be decaying, not coasting");

    advance(&fling, now, 120, Duration::from_millis(16));
    assert!(
        fling.is_settled(),
        "two seconds is long past the end of a fling"
    );
}

#[test]
fn meeting_the_end_of_the_content_stops_it() {
    let offset = reactive_core::signal(90.0);
    let fling = Fling::start(offset, 2000.0, || (0.0, 100.0)).expect("fast enough to carry");
    advance(
        &fling,
        reactive_core::thread_clock_now(),
        6,
        Duration::from_millis(16),
    );
    assert_eq!(offset.peek(), 100.0, "it stops at the bound, not past it");
    assert!(
        fling.is_settled(),
        "reaching the end of the content ends the fling"
    );
}

#[test]
fn a_hand_on_the_screen_stops_it_where_it_stands() {
    let offset = reactive_core::signal(0.0);
    let fling = Fling::start(offset, 1500.0, || (0.0, 10_000.0)).expect("fast enough to carry");
    let now = advance(
        &fling,
        reactive_core::thread_clock_now(),
        3,
        Duration::from_millis(16),
    );
    let caught = offset.peek();
    fling.stop();
    advance(&fling, now, 10, Duration::from_millis(16));
    assert_eq!(offset.peek(), caught, "it kept the offset it had reached");
}

#[test]
fn a_pause_mid_gesture_is_not_a_fling() {
    let mut velocity = GestureVelocity::default();
    velocity.record(20.0);
    reactive_core::advance_clock(Duration::from_millis(120));
    velocity.record(1.0);
    assert_eq!(
        velocity.take(),
        0.0,
        "a gesture that paused was let go of, not thrown"
    );
}

#[test]
fn a_gesture_held_still_before_it_is_let_go_of_is_not_a_fling() {
    let mut velocity = GestureVelocity::default();
    for _ in 0..6 {
        velocity.record(20.0);
        reactive_core::advance_clock(Duration::from_millis(16));
    }
    reactive_core::advance_clock(Duration::from_millis(120));
    assert_eq!(velocity.take(), 0.0);
}

#[test]
fn a_steady_gesture_is_measured_at_its_pace_on_the_timer_clock() {
    let mut velocity = GestureVelocity::default();
    velocity.record(0.0);
    for _ in 0..6 {
        reactive_core::advance_clock(Duration::from_millis(20));
        velocity.record(-10.0);
    }
    let speed = velocity.take();
    assert!(
        (speed + 500.0).abs() < 25.0,
        "10 px each 20 ms the way it went is 500 px a second: {speed}"
    );
    assert_eq!(velocity.take(), 0.0, "and taking it starts over from rest");
}

#[test]
fn moves_handled_together_are_measured_as_the_hand_made_them() {
    let mut velocity = GestureVelocity::default();
    let start = reactive_core::thread_clock_now();
    let step = Duration::from_millis(20);
    reactive_core::advance_clock(step * 10);

    for n in 0..7 {
        reactive_core::during_event(start + step * n, || velocity.record(-10.0));
    }

    let speed = velocity.take();
    assert!(
        (speed + 500.0).abs() < 25.0,
        "10 px each 20 ms the hand moved is 500 px a second, however late it was handled: {speed}"
    );
}

#[test]
fn a_zero_time_scale_lands_where_the_decay_would_have_stopped() {
    let stepped = reactive_core::signal(0.0);
    let reference =
        Fling::start(stepped, 1200.0, || (0.0, 10_000.0)).expect("fast enough to carry");
    advance(
        &reference,
        reactive_core::thread_clock_now(),
        5000,
        Duration::from_millis(1),
    );
    assert!(reference.is_settled());

    let offset = reactive_core::signal(0.0);
    let fling = Fling::start(offset, 1200.0, || (0.0, 10_000.0)).expect("fast enough to carry");
    fling.tick(reactive_core::thread_clock_now(), 0.0);
    assert!(
        fling.is_settled(),
        "a zero scale must end it, not freeze it"
    );
    assert!(
        (offset.peek() - stepped.peek()).abs() < 2.0,
        "{} against {}",
        offset.peek(),
        stepped.peek()
    );
}

#[test]
fn a_zero_time_scale_still_stops_at_the_end_of_the_content() {
    let offset = reactive_core::signal(90.0);
    let fling = Fling::start(offset, 2000.0, || (0.0, 100.0)).expect("fast enough to carry");
    fling.tick(reactive_core::thread_clock_now(), 0.0);
    assert_eq!(offset.peek(), 100.0);
    assert!(fling.is_settled());
}

#[test]
fn momentum_is_not_cut_short_by_reduced_motion() {
    let offset = reactive_core::signal(0.0);
    let fling = Fling::start(offset, 1200.0, || (0.0, 10_000.0)).expect("fast enough to carry");
    assert!(!fling.reducible());
}

#[test]
fn a_fling_moves_on_the_first_frame_after_the_release() {
    let offset = reactive_core::signal(0.0);
    let fling = Fling::start(offset, 1200.0, || (0.0, 10_000.0)).expect("fast enough to carry");
    fling.tick(
        reactive_core::thread_clock_now() + Duration::from_millis(16),
        1.0,
    );
    assert!(
        offset.peek() > 0.0,
        "the frame after the release already carries it"
    );
}
