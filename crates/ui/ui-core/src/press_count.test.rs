use super::*;

fn press_at(x: f64, y: f64, button: PointerButton, count: Option<PressCount>) -> Event {
    Event::PointerPressed {
        x,
        y,
        button,
        source: platform_core::PointerSource::Mouse,
        count,
    }
}

/// What the runner tells the press: the count it carries once counted.
fn counted(x: f64, y: f64, button: PointerButton, reported: Option<PressCount>) -> u8 {
    let mut event = press_at(x, y, button, reported);
    count_press(&mut event);
    match event {
        Event::PointerPressed {
            count: Some(count), ..
        } => count.get(),
        _ => panic!("a counted press carries its count"),
    }
}

fn primary(x: f64, y: f64) -> u8 {
    counted(x, y, PointerButton::Primary, None)
}

fn press_after(at: Instant, after: Duration, x: f64) -> Press {
    Press {
        at: at + after,
        x,
        y: 0.0,
        button: PointerButton::Primary,
    }
}

/// **Presses of one button close together count up**, a double press then a triple, and on past three for as long as they keep coming.
#[test]
fn presses_close_together_in_place_and_time_count_up() {
    assert_eq!(primary(10.0, 10.0), 1);
    assert_eq!(primary(11.0, 10.0), 2);
    assert_eq!(primary(11.0, 11.0), 3);
    assert_eq!(primary(11.0, 11.0), 4);
}

/// **The double-press interval is the whole of the run's reach in time**: a press as long after the last as the interval still counts on, and one any later starts a run.
#[test]
fn a_press_within_the_interval_counts_on_and_one_past_it_starts_over() {
    let start = Instant::now();
    let mut counter = PressCounter::default();
    assert_eq!(
        counter.count(press_after(start, Duration::ZERO, 0.0), None),
        PressCount::ONE
    );
    assert_eq!(
        counter.count(press_after(start, DOUBLE_PRESS, 0.0), None),
        PressCount::TWO
    );
    let later = DOUBLE_PRESS * 2 + Duration::from_millis(1);
    assert_eq!(
        counter.count(press_after(start, later, 0.0), None),
        PressCount::ONE
    );
}

/// **The timer clock is the one a press is counted on**, so a test or a scripted drive that moves it on past the interval separates two presses without waiting.
#[test]
fn moving_the_timer_clock_past_the_interval_makes_the_next_press_a_single_one() {
    assert_eq!(primary(0.0, 0.0), 1);
    assert_eq!(primary(0.0, 0.0), 2);
    reactive_core::advance_timer_clock(DOUBLE_PRESS + Duration::from_millis(1));
    assert_eq!(primary(0.0, 0.0), 1, "the interval has passed");
}

/// **A press away from the last one starts a run**, as does one of another button.
#[test]
fn a_press_far_from_the_last_or_of_another_button_counts_one() {
    assert_eq!(primary(10.0, 10.0), 1);
    let far = 10.0 + f64::from(TAP_SLOP) + 1.0;
    assert_eq!(primary(far, 10.0), 1, "past the slop of the last press");
    assert_eq!(
        counted(far, 10.0, PointerButton::Secondary, None),
        1,
        "another button"
    );
    assert_eq!(primary(far, 10.0), 1, "and back to the first");
}

/// **A count the platform reports wins**, close together or not, and a press it leaves uncounted after one goes on from what it reported.
#[test]
fn the_platforms_own_count_wins_where_it_reports_one() {
    assert_eq!(primary(0.0, 0.0), 1);
    assert_eq!(
        counted(0.0, 0.0, PointerButton::Primary, Some(PressCount::ONE)),
        1,
        "the platform says this one starts a run"
    );
    assert_eq!(
        counted(500.0, 0.0, PointerButton::Primary, PressCount::new(5)),
        5,
        "the platform says this one is the fifth"
    );
    assert_eq!(primary(500.0, 0.0), 6);
}

/// **Anything but a press is left as it was.**
#[test]
fn counting_leaves_every_other_event_alone() {
    let moved = Event::PointerMoved {
        x: 1.0,
        y: 2.0,
        source: platform_core::PointerSource::Mouse,
    };
    let mut event = moved.clone();
    count_press(&mut event);
    assert_eq!(event, moved);
}

/// **A box's run goes on only through presses it took**: one the window counted second, after a first that landed elsewhere, is the box's first.
#[test]
fn a_boxs_run_goes_on_only_where_it_took_the_press_before() {
    let mut run = PressRun::default();
    assert_eq!(run.take(Some(PressCount::TWO)), PressCount::ONE);
    assert_eq!(run.take(Some(PressCount::THREE)), PressCount::TWO);
    assert_eq!(
        run.take(PressCount::new(5)),
        PressCount::ONE,
        "the fourth landed elsewhere"
    );
    assert_eq!(run.take(Some(PressCount::ONE)), PressCount::ONE);
    assert_eq!(run.take(None), PressCount::ONE, "nobody counted it");
}
