use std::num::NonZeroU64;
use std::time::Duration;

use super::*;
use crate::runtime::set_current_surface;
use crate::{fire_timers, run_after};

const STEP: Duration = Duration::from_millis(16);

fn handle(id: u64) -> SurfaceHandle {
    SurfaceHandle::from_raw(NonZeroU64::new(id).expect("a surface id counts from one"))
}

#[test]
fn a_stall_in_real_time_moves_nothing() {
    let fired = std::rc::Rc::new(std::cell::Cell::new(false));
    let _timer = run_after(Duration::from_millis(1), {
        let fired = fired.clone();
        move || fired.set(true)
    });
    let before = clock_now();

    std::thread::sleep(Duration::from_millis(30));
    fire_timers();

    assert_eq!(clock_now(), before, "the wall moved and the clock did not");
    assert!(!fired.get(), "a wait passes only as its driver moves time");
}

#[test]
fn advancing_moves_it_by_exactly_that_much() {
    let before = clock_now();
    advance_clock(STEP);
    advance_clock(STEP);
    assert_eq!(clock_now() - before, STEP * 2);
}

#[test]
fn a_runner_moves_it_to_its_own_time_and_never_back() {
    let before = thread_clock_now();
    advance_clock_to(before + STEP, wall_now());
    assert_eq!(thread_clock_now(), before + STEP);

    advance_clock_to(before, wall_now());
    assert_eq!(
        thread_clock_now(),
        before + STEP,
        "a source reading behind it holds it where it is"
    );
}

#[test]
fn a_surface_runs_ahead_of_the_thread_by_what_moved_it_alone() {
    let thread = thread_clock_now();
    advance_surface_clock(handle(4), STEP);

    let previous = set_current_surface(Some(handle(4)));
    let on_it = clock_now();
    set_current_surface(previous);

    assert_eq!(on_it, thread + STEP);
    assert_eq!(
        thread_clock_now(),
        thread,
        "the thread's stays where it was"
    );
}

#[test]
fn an_event_is_timed_by_its_own_stamp_and_never_moves_the_clock_back() {
    let handled = thread_clock_now() + STEP * 3;
    advance_clock_to(handled, wall_now());
    let (first, second) = (handled - STEP * 2, handled - STEP);

    let timed = [first, second].map(|at| during_event(at, event_time));

    assert_eq!(timed, [first, second], "each event reads when it happened");
    assert_eq!(
        thread_clock_now(),
        handled,
        "stamps behind the clock leave it where it is"
    );
}

#[test]
fn an_event_stamped_ahead_of_the_clock_brings_the_clock_up_to_it() {
    let at = thread_clock_now() + STEP;

    during_event(at, || {});

    assert_eq!(thread_clock_now(), at);
}

#[test]
fn outside_an_event_its_time_is_the_clock() {
    let at = thread_clock_now();
    during_event(at, || {});
    advance_clock(STEP);

    assert_eq!(event_time(), clock_now());
}

#[test]
fn an_event_on_a_surface_is_timed_on_that_surface_clock() {
    advance_surface_clock(handle(5), STEP);
    let at = thread_clock_now();

    let previous = set_current_surface(Some(handle(5)));
    let timed = during_event(at, event_time);
    set_current_surface(previous);

    assert_eq!(timed, at + STEP);
}

#[test]
fn an_event_whose_handling_unwinds_leaves_no_time_behind() {
    let at = thread_clock_now();
    let unwound = std::panic::catch_unwind(|| during_event(at, || panic!("the handler failed")));
    advance_clock(STEP);

    assert!(unwound.is_err());
    assert_eq!(event_time(), clock_now());
}

#[test]
fn the_wall_clock_starts_at_a_fixed_date_and_moves_with_the_clock() {
    let start = scripted_date();
    assert_eq!(wall_now(), start);

    advance_clock(STEP);
    assert_eq!(wall_now(), start + STEP);
    during_event(thread_clock_now() + STEP, || {});
    assert_eq!(wall_now(), start + STEP, "an event carries no date");

    advance_surface_clock(handle(4), STEP);
    let previous = set_current_surface(Some(handle(4)));
    assert_eq!(wall_now(), start + STEP * 2);
    set_current_surface(previous);
    assert_eq!(wall_now(), start + STEP);
}

#[test]
fn a_night_the_machine_slept_through_counts_in_the_age_of_something() {
    const NIGHT: Duration = Duration::from_secs(8 * 60 * 60);
    let evening = Moment::now();
    advance_clock_to(thread_clock_now() + STEP, wall_now() + NIGHT);
    assert_eq!(evening.elapsed(), NIGHT);
}

#[test]
fn a_wall_clock_set_back_takes_nothing_off_the_age_of_something() {
    let then = Moment::now();
    let an_hour_back = wall_now() - Duration::from_secs(60 * 60);
    advance_clock_to(thread_clock_now(), an_hour_back);
    assert_eq!(wall_now(), an_hour_back);
    assert_eq!(then.elapsed(), Duration::ZERO);
    advance_clock(STEP);
    assert_eq!(then.elapsed(), STEP);
}
