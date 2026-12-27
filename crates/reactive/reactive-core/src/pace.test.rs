use std::cell::Cell;
use std::num::NonZeroU64;

use super::*;
use crate::{
    SurfaceHandle, advance_clock, advance_surface_clock, cancel_timers_for, dispose_owner,
    dispose_surface, enter_surface, fire_timers, live_cell_count, live_signal_count, owner_scope,
    provide_context, reset_runtime, set_surface_enter_hook, with_context, with_current_surface,
};

const STEP: Duration = Duration::from_millis(10);
const WAIT: Duration = Duration::from_millis(100);

type Ran = Rc<RefCell<Vec<u32>>>;

fn ran() -> (Ran, impl Fn(u32) + 'static) {
    let ran = Ran::default();
    let sink = Rc::clone(&ran);
    (ran, move |value| sink.borrow_mut().push(value))
}

fn pass(by: Duration) {
    advance_clock(by);
    fire_timers();
}

/// What ran, and how many milliseconds in, of the values 1, 2, 3… called at each of `calls`.
fn runs_of(pace: Pace, calls: &[u64]) -> Vec<(u64, u32)> {
    let now = Rc::new(Cell::new(0));
    let ran = Rc::new(RefCell::new(Vec::new()));
    let (at, sink) = (Rc::clone(&now), Rc::clone(&ran));
    let scope = owner_scope();
    let paced = pace.run(AtDisposal::Cancel, move |value| {
        sink.borrow_mut().push((at.get(), value));
    });
    let mut value = 0;
    let end = calls.last().expect("a call") + 1_000;
    for millis in (0..=end).step_by(STEP.as_millis() as usize) {
        if millis > 0 {
            now.set(millis);
            pass(STEP);
        }
        if calls.contains(&millis) {
            value += 1;
            paced.call(value);
        }
    }
    let owner = scope.id();
    drop(scope);
    dispose_owner(owner);
    ran.take()
}

#[test]
fn a_debounce_runs_once_the_calls_stop_or_as_they_begin_or_both() {
    let burst = [0, 40, 80];
    let debounce = || Pace::debounce(WAIT);
    assert_eq!(runs_of(debounce(), &burst), [(180, 3)]);
    assert_eq!(
        runs_of(debounce().edge(PaceEdge::Trailing), &burst),
        [(180, 3)]
    );
    assert_eq!(
        runs_of(debounce().edge(PaceEdge::Leading), &burst),
        [(0, 1)]
    );
    assert_eq!(
        runs_of(debounce().edge(PaceEdge::Both), &burst),
        [(0, 1), (180, 3)]
    );
}

#[test]
fn a_debounce_called_once_runs_once_whichever_its_edge() {
    let debounce = || Pace::debounce(WAIT);
    assert_eq!(
        runs_of(debounce().edge(PaceEdge::Trailing), &[0]),
        [(100, 1)]
    );
    assert_eq!(runs_of(debounce().edge(PaceEdge::Leading), &[0]), [(0, 1)]);
    assert_eq!(runs_of(debounce().edge(PaceEdge::Both), &[0]), [(0, 1)]);
}

#[test]
fn a_debounce_at_rest_starts_a_new_burst() {
    let calls = [0, 40, 300, 340];
    let debounce = || Pace::debounce(WAIT);
    assert_eq!(
        runs_of(debounce().edge(PaceEdge::Leading), &calls),
        [(0, 1), (300, 3)]
    );
    assert_eq!(
        runs_of(debounce().edge(PaceEdge::Both), &calls),
        [(0, 1), (140, 2), (300, 3), (440, 4)]
    );
}

#[test]
fn a_throttle_runs_once_a_window_with_the_first_or_the_latest_or_both() {
    let steady: Vec<u64> = (0..=240).step_by(30).collect();
    let throttle = || Pace::throttle(WAIT);
    let both = [(0, 1), (100, 4), (200, 7), (300, 9)];
    assert_eq!(runs_of(throttle(), &steady), both);
    assert_eq!(runs_of(throttle().edge(PaceEdge::Both), &steady), both);
    assert_eq!(
        runs_of(throttle().edge(PaceEdge::Leading), &steady),
        [(0, 1), (120, 5), (240, 9)]
    );
    assert_eq!(
        runs_of(throttle().edge(PaceEdge::Trailing), &steady),
        [(100, 4), (220, 8), (340, 9)]
    );
}

#[test]
fn a_throttle_called_once_runs_once() {
    let throttle = || Pace::throttle(WAIT);
    assert_eq!(runs_of(throttle().edge(PaceEdge::Both), &[0]), [(0, 1)]);
    assert_eq!(runs_of(throttle().edge(PaceEdge::Leading), &[0]), [(0, 1)]);
    assert_eq!(
        runs_of(throttle().edge(PaceEdge::Trailing), &[0]),
        [(100, 1)]
    );
}

#[test]
fn what_waits_runs_at_the_limit_though_the_calls_never_stop() {
    let calls: Vec<u64> = (0..=600).step_by(50).collect();
    assert_eq!(runs_of(Pace::debounce(WAIT), &calls), [(700, 13)]);
    assert_eq!(
        runs_of(
            Pace::debounce(WAIT).at_most(Duration::from_millis(270)),
            &calls
        ),
        // The second began to wait at 300, with the call after the first ran.
        [(270, 6), (570, 12), (700, 13)]
    );
}

#[test]
fn a_debounce_that_ran_at_its_limit_is_still_in_the_same_burst() {
    let calls: Vec<u64> = (0..=300).step_by(50).collect();
    assert_eq!(
        runs_of(
            Pace::debounce(WAIT)
                .edge(PaceEdge::Both)
                .at_most(Duration::from_millis(120)),
            &calls
        ),
        [(0, 1), (170, 4), (320, 7)]
    );
}

#[test]
fn the_wait_is_read_at_each_call() {
    let wait = signal(WAIT);
    let (ran, run) = ran();
    let paced = Pace::debounce(wait).run(AtDisposal::Cancel, run);
    paced.call(1);
    wait.set(WAIT * 3);
    pass(WAIT);
    assert_eq!(ran.take(), [1]);

    paced.call(2);
    pass(WAIT * 2);
    assert!(ran.borrow().is_empty());
    pass(WAIT);
    assert_eq!(ran.take(), [2]);
}

#[test]
fn flushing_runs_what_waits_in_the_call_and_nothing_at_rest() {
    let (ran, run) = ran();
    let paced = Pace::debounce(WAIT)
        .edge(PaceEdge::Both)
        .run(AtDisposal::Cancel, run);
    paced.flush();
    assert!(ran.borrow().is_empty());

    paced.call(1);
    paced.call(2);
    paced.flush();
    assert_eq!(ran.take(), [1, 2]);
    paced.flush();
    pass(WAIT * 2);
    assert!(ran.borrow().is_empty());

    paced.call(3);
    paced.call(4);
    paced.flush();
    paced.call(5);
    assert_eq!(ran.take(), [3, 4, 5], "a debounce is at rest once flushed");
}

#[test]
fn a_throttle_keeps_its_rate_across_a_flush() {
    let (ran, run) = ran();
    let paced = Pace::throttle(WAIT).run(AtDisposal::Cancel, run);
    paced.call(1);
    paced.call(2);
    pass(WAIT / 2);
    paced.flush();
    assert_eq!(ran.take(), [1, 2]);

    paced.call(3);
    pass(WAIT / 2);
    assert!(
        ran.borrow().is_empty(),
        "the flush counted as this window's"
    );
    pass(WAIT / 2);
    assert_eq!(ran.take(), [3]);
}

#[test]
fn canceling_forgets_what_waits_and_the_next_call_is_as_the_first() {
    let (ran, run) = ran();
    let paced = Pace::throttle(WAIT).run(AtDisposal::Run, run);
    paced.cancel();
    paced.call(1);
    paced.call(2);
    paced.cancel();
    pass(WAIT * 2);
    assert_eq!(ran.take(), [1]);

    paced.call(3);
    paced.cancel();
    paced.call(4);
    assert_eq!(ran.take(), [3, 4]);
}

#[test]
fn what_waits_as_its_owner_goes_runs_with_the_owner_s_signals_or_is_forgotten() {
    for (at_disposal, written) in [(AtDisposal::Run, Some(5)), (AtDisposal::Cancel, None)] {
        let store = Rc::new(Cell::new(None));
        let scope = owner_scope();
        let offset = signal(3);
        let sink = Rc::clone(&store);
        let save = Pace::debounce(WAIT).run(at_disposal, move |value: u32| {
            sink.set(Some(value + offset.peek()));
        });
        save.call(1);
        save.call(2);
        let owner = scope.id();
        drop(scope);

        dispose_owner(owner);
        assert_eq!(store.take(), written, "{at_disposal:?}");

        save.call(7);
        save.flush();
        pass(WAIT * 2);
        assert_eq!(store.get(), None, "a call after the end runs nothing");
        assert!(!save.is_pending());
    }
}

#[test]
fn a_call_as_a_component_below_goes_is_not_lost() {
    let (ran, run) = ran();
    let page = owner_scope();
    let save = Pace::debounce(WAIT).run(AtDisposal::Run, run);
    let row = owner_scope();
    on_cleanup(move || save.call(1));
    drop(row);
    let owner = page.id();
    drop(page);
    dispose_owner(owner);
    assert_eq!(ran.take(), [1]);
}

#[test]
fn made_under_an_owner_opened_detached_it_outlives_the_component_and_ends_with_that_owner() {
    let (ran, run) = ran();
    let (signals, cells) = (live_signal_count(), live_cell_count());
    let component = owner_scope();
    let scope = detached(owner_scope);
    let save = Pace::debounce(WAIT).run(AtDisposal::Run, run);
    let kept = scope.id();
    drop(scope);
    let owner = component.id();
    drop(component);
    dispose_owner(owner);

    save.call(1);
    assert!(save.is_pending());
    pass(WAIT);
    save.call(2);
    assert_eq!(ran.take(), [1]);
    dispose_owner(kept);
    assert_eq!(ran.take(), [2]);
    assert_eq!((live_signal_count(), live_cell_count()), (signals, cells));
}

#[test]
fn a_reset_forgets_what_waits_with_the_signals_it_would_use() {
    let (ran, run) = ran();
    let save = Pace::debounce(WAIT).run(AtDisposal::Run, run);
    save.call(1);
    reset_runtime();
    save.call(2);
    save.flush();
    pass(WAIT * 2);
    assert!(ran.borrow().is_empty());
    assert!(!save.is_pending());
}

#[test]
fn a_call_from_inside_the_run_starts_a_new_burst() {
    let ran = Ran::default();
    let handle: Rc<Cell<Option<Paced<u32>>>> = Rc::default();
    let (sink, own) = (Rc::clone(&ran), Rc::clone(&handle));
    let paced = Pace::debounce(WAIT).run(AtDisposal::Cancel, move |value| {
        sink.borrow_mut().push(value);
        if value < 3
            && let Some(paced) = own.get()
        {
            paced.call(value + 1);
        }
    });
    handle.set(Some(paced));
    paced.call(1);
    pass(WAIT);
    assert_eq!(ran.take(), [1]);
    paced.flush();
    assert_eq!(ran.take(), [2]);
    pass(WAIT);
    assert_eq!(ran.take(), [3]);
    pass(WAIT * 2);
    assert!(ran.borrow().is_empty());
}

struct Theme(&'static str);

#[test]
fn it_runs_in_its_own_surface_and_owner_whoever_calls_it() {
    let [mine, other] = surfaces();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let paced = enter_surface(Some(mine), || {
        let _scope = owner_scope();
        provide_context(Theme("mine"));
        Pace::throttle(WAIT).run(AtDisposal::Cancel, move |value: u32| {
            let theme = with_context(|theme: &Theme| theme.0);
            sink.borrow_mut()
                .push((value, crate::current_surface(), theme));
        })
    });
    enter_surface(Some(other), || {
        let _scope = owner_scope();
        provide_context(Theme("other"));
        paced.call(1);
        paced.call(2);
        paced.flush();
        paced.call(3);
    });
    pass(WAIT);
    let expected = [1, 2, 3].map(|value| (value, Some(mine), Some("mine")));
    assert_eq!(seen.take(), expected);
    dispose_surface(mine);
    dispose_surface(other);
}

#[test]
fn made_detached_it_goes_on_past_the_surface_it_was_made_in() {
    let [closing, _] = surfaces();
    let in_it = |pace: Pace| {
        let (ran, run) = ran();
        let paced = enter_surface(Some(closing), || {
            detached(|| pace.run(AtDisposal::Run, run))
        });
        (ran, paced)
    };
    let (sent, send) = in_it(Pace::throttle(WAIT));
    let (saved, save) = in_it(Pace::debounce(WAIT).at_most(WAIT * 2));
    send.call(1);
    send.call(2);
    save.call(1);
    advance_surface_clock(closing, WAIT / 2);
    dispose_surface(closing);
    cancel_timers_for(closing);

    send.call(3);
    assert_eq!(*sent.borrow(), [1], "a value still waits");
    assert!(send.is_pending() && save.is_pending());
    pass(WAIT / 2);
    assert_eq!(sent.take(), [1, 3]);
    assert_eq!(saved.take(), [1], "what had passed there counts");

    for value in 2..=6 {
        save.call(value);
        pass(WAIT / 2);
    }
    assert_eq!(saved.take(), [5], "and so does the limit from then on");
    pass(WAIT);
    assert_eq!(saved.take(), [6]);
}

#[test]
fn a_call_after_the_wait_starts_a_new_burst_though_no_timer_has_fired_yet() {
    for tempo in [Pace::debounce, Pace::throttle] {
        for edge in [PaceEdge::Leading, PaceEdge::Both] {
            let (ran, run) = ran();
            let press = tempo(WAIT).edge(edge).run(AtDisposal::Cancel, run);
            press.call(1);
            advance_clock(WAIT);
            press.call(2);
            assert_eq!(ran.take(), [1, 2], "{edge:?}");
            press.cancel();
        }
    }
}

#[test]
fn a_call_after_the_wait_takes_the_place_of_what_still_waits_for_the_timers() {
    let (ran, run) = ran();
    let send = Pace::throttle(WAIT).run(AtDisposal::Cancel, run);
    send.call(1);
    send.call(2);
    advance_clock(WAIT);
    send.call(3);
    assert_eq!(*ran.borrow(), [1]);
    fire_timers();
    assert_eq!(ran.take(), [1, 3]);
}

#[test]
fn each_waits_on_the_clock_of_its_own_surface() {
    let [ahead, behind] = surfaces();
    let (ran, run) = ran();
    let run = Rc::new(run);
    let paced = [ahead, behind].map(|surface| {
        let run = Rc::clone(&run);
        enter_surface(Some(surface), || {
            Pace::debounce(WAIT).run(AtDisposal::Cancel, move |value| run(value))
        })
    });
    paced[0].call(1);
    paced[1].call(2);
    advance_surface_clock(ahead, WAIT);
    fire_timers();
    assert_eq!(ran.take(), [1]);
    pass(WAIT);
    assert_eq!(ran.take(), [2]);
    dispose_surface(ahead);
    dispose_surface(behind);
}

fn surfaces() -> [SurfaceHandle; 2] {
    set_surface_enter_hook(|surface, run| with_current_surface(surface, run));
    [901, 902].map(|id| SurfaceHandle::from_raw(NonZeroU64::new(id).expect("not zero")))
}

#[test]
fn whether_a_value_waits_wakes_its_reader_once_a_change() {
    let (_, run) = ran();
    let save = Pace::debounce(WAIT).run(AtDisposal::Cancel, run);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    effect(move || sink.borrow_mut().push(save.is_pending()));
    assert_eq!(seen.take(), [false]);

    save.call(1);
    save.call(2);
    assert_eq!(seen.take(), [true]);
    pass(WAIT);
    assert_eq!(seen.take(), [false]);
    save.call(3);
    save.cancel();
    assert_eq!(seen.take(), [true, false]);
}

#[test]
fn whoever_calls_it_from_an_effect_follows_nothing_of_it() {
    let wait = signal(WAIT);
    let read = signal(0);
    let source = signal(1);
    let paced = Pace::throttle(wait).run(AtDisposal::Cancel, move |_: u32| {
        read.get();
    });
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    effect(move || {
        count.set(count.get() + 1);
        paced.call(source.get());
    });
    wait.set(WAIT * 2);
    read.set(1);
    assert_eq!(runs.get(), 1);
    source.set(2);
    assert_eq!(runs.get(), 2);
}

mod delayed {
    use super::*;

    const TYPING: Duration = Duration::from_millis(300);

    fn until_typed(text: &str) -> Duration {
        if text.is_empty() {
            Duration::ZERO
        } else {
            TYPING
        }
    }

    fn typed(text: &str) -> (RwSignal<String>, ReadSignal<String>) {
        let query = signal(text.to_owned());
        let asked = crate::delayed(query.peek(), |text| until_typed(text), move || query.get());
        (query, asked)
    }

    #[test]
    fn a_value_is_taken_once_it_has_held_for_its_wait() {
        let (query, asked) = typed("");
        query.set("t".to_owned());
        pass(TYPING / 2);
        query.set("te".to_owned());
        pass(TYPING / 2);
        assert_eq!(asked.get(), "");
        pass(TYPING / 2);
        assert_eq!(asked.get(), "te");
    }

    #[test]
    fn a_value_that_waits_for_nothing_is_taken_in_the_same_flush() {
        let (query, asked) = typed("tea");
        query.set("team".to_owned());
        query.set(String::new());
        assert_eq!(asked.get(), "");
        pass(TYPING * 2);
        assert_eq!(asked.get(), "", "and what waited is forgotten");
    }

    #[test]
    fn going_back_to_the_value_shown_cancels_the_wait() {
        let (query, asked) = typed("tea");
        query.set("team".to_owned());
        pass(TYPING / 2);
        query.set("tea".to_owned());
        query.set("team".to_owned());
        pass(TYPING / 2);
        assert_eq!(asked.get(), "tea", "it had to hold from then on");
        pass(TYPING / 2);
        assert_eq!(asked.get(), "team");
    }

    #[test]
    fn it_starts_where_it_is_told_though_the_value_is_already_another() {
        let sending = signal(true);
        let is_slow = crate::delayed(
            false,
            |on| if *on { TYPING } else { Duration::ZERO },
            move || sending.get(),
        );
        assert!(!is_slow.get());
        pass(TYPING);
        assert!(is_slow.get());
        sending.set(false);
        assert!(!is_slow.get());
    }

    #[test]
    fn a_change_that_leaves_the_value_as_it_was_does_not_start_the_wait_again() {
        let (count, unread) = (signal(0), signal(0));
        let shown = crate::delayed(
            false,
            |_| TYPING,
            move || {
                unread.get();
                count.get() > 0
            },
        );
        count.set(1);
        pass(TYPING / 2);
        count.set(2);
        unread.set(1);
        pass(TYPING / 2);
        assert!(shown.get());
    }

    #[test]
    fn a_reader_wakes_once_for_each_value_taken() {
        let (query, asked) = typed("");
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        effect(move || sink.borrow_mut().push(asked.get()));
        for text in ["t", "te", "tea"] {
            query.set(text.to_owned());
        }
        pass(TYPING);
        query.set(String::new());
        assert_eq!(seen.take(), ["", "tea", ""]);
    }

    #[test]
    fn a_value_gone_as_its_wait_ends_is_never_shown() {
        let (query, asked) = typed("");
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        effect(move || sink.borrow_mut().push(asked.get()));
        query.set("tea".to_owned());
        advance_clock(TYPING);
        batch(|| {
            query.set(String::new());
            fire_timers();
        });
        pass(TYPING * 2);
        assert_eq!(seen.take(), [""]);

        query.set("tea".to_owned());
        advance_clock(TYPING);
        batch(|| {
            fire_timers();
            query.set("teas".to_owned());
        });
        pass(TYPING / 2);
        assert!(seen.borrow().is_empty(), "another has yet to hold");
        pass(TYPING / 2);
        assert_eq!(seen.take(), ["teas"]);
    }

    #[test]
    fn what_still_waits_as_its_owner_goes_is_forgotten() {
        let query = signal(String::new());
        let scope = owner_scope();
        crate::delayed(String::new(), |text| until_typed(text), move || query.get());
        query.set("tea".to_owned());
        let owner = scope.id();
        drop(scope);
        dispose_owner(owner);
        assert_eq!(crate::next_timer_due(), None);
        pass(TYPING * 2);
    }
}

#[test]
fn an_application_that_may_not_run_again_runs_what_waits_to_land_and_goes_on_from_there() {
    reset_runtime();
    let (landed, land) = ran();
    let (shown, show) = ran();
    let writing = Pace::debounce(WAIT).run(AtDisposal::Run, land);
    let showing = Pace::debounce(WAIT).run(AtDisposal::Cancel, show);
    writing.call(1);
    showing.call(1);

    crate::tell_leaving();
    assert_eq!(*landed.borrow(), [1]);
    assert!(!writing.is_pending());
    assert!(shown.borrow().is_empty() && showing.is_pending());

    pass(WAIT);
    assert_eq!(*landed.borrow(), [1], "what ran as it left runs once");
    assert_eq!(*shown.borrow(), [1]);
    writing.call(2);
    pass(WAIT);
    assert_eq!(*landed.borrow(), [1, 2]);
}
