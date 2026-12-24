use std::cell::{Cell, RefCell};
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::*;
use crate::runtime::{current_surface, set_current_surface, set_surface_enter_hook};
use crate::{
    OwnerId, PanicCatch, advance_clock, advance_surface_clock, clock_now, dispose_owner, effect,
    owner_scope, provide_context, set_panic_catch, signal, with_context,
};

const DELAY: Duration = Duration::from_millis(500);

fn counter() -> (Rc<Cell<u32>>, impl FnOnce() + 'static) {
    let fired = Rc::new(Cell::new(0));
    let sink = fired.clone();
    (fired, move || sink.set(sink.get() + 1))
}

fn pass(by: Duration) {
    advance_clock(by);
    fire_timers();
}

#[test]
fn it_runs_once_its_delay_has_passed_and_never_again() {
    let (fired, done) = counter();
    let timer = run_after(DELAY, done);

    pass(DELAY / 2);
    assert_eq!(fired.get(), 0);
    assert!(timer.is_pending());

    pass(DELAY);
    assert_eq!(fired.get(), 1);
    assert!(!timer.is_pending());

    pass(DELAY * 4);
    assert_eq!(fired.get(), 1);
}

#[test]
fn dropping_it_cancels_it() {
    let (fired, done) = counter();
    drop(run_after(DELAY, done));
    assert_eq!(pending_timer_count(), 0);
    pass(DELAY * 2);
    assert_eq!(fired.get(), 0);
}

#[test]
fn the_earliest_deadline_reads_the_same_until_it_changes() {
    assert_eq!(next_timer_due(), None);
    let (_, done) = counter();
    let later = run_after(DELAY * 2, done);
    let due = next_timer_due().expect("a deadline");

    advance_clock(DELAY / 2);
    assert_eq!(
        next_timer_due(),
        Some(due),
        "time passing moves no deadline"
    );

    let (_, done) = counter();
    let sooner = run_after(DELAY, done);
    let earlier = next_timer_due().expect("a deadline");
    assert!(earlier < due, "a sooner timer is the new deadline");

    later.pause();
    drop(sooner);
    assert_eq!(next_timer_due(), None, "a paused timer has no deadline");
}

#[test]
fn the_loop_is_told_when_to_wake() {
    assert_eq!(next_timer_due(), None, "nothing to wake for");
    let (_, done) = counter();
    let later = run_after(DELAY * 2, done);
    let (_, done) = counter();
    let sooner = run_after(DELAY, done);

    assert_eq!(
        next_timer_due(),
        Some(clock_now() + DELAY),
        "exactly the sooner delay from now"
    );
    drop((later, sooner));
}

#[test]
fn a_paused_timer_keeps_what_was_left_and_wakes_nobody() {
    let (fired, done) = counter();
    let timer = run_after(DELAY, done);
    pass(DELAY / 2);
    timer.pause();
    assert!(timer.is_paused());

    pass(DELAY * 4);
    assert_eq!(fired.get(), 0, "paused, it does not come due");
    assert_eq!(next_timer_due(), None, "and the loop sleeps until woken");

    timer.resume();
    assert!(!timer.is_paused());
    pass(DELAY / 4);
    assert_eq!(fired.get(), 0, "half of the delay was still left");
    pass(DELAY / 2);
    assert_eq!(fired.get(), 1);
}

#[test]
fn due_timers_run_earliest_first() {
    let order = Rc::new(RefCell::new(Vec::new()));
    let push = |name: &'static str| {
        let order = order.clone();
        move || order.borrow_mut().push(name)
    };
    let _late = run_after(DELAY * 2, push("late"));
    let _early = run_after(DELAY, push("early"));
    pass(DELAY * 3);
    assert_eq!(*order.borrow(), ["early", "late"]);
}

#[test]
fn a_callback_may_cancel_one_that_is_also_due() {
    let (fired, done) = counter();
    let second: Rc<RefCell<Option<Timer>>> = Rc::new(RefCell::new(None));
    let _first = run_after(DELAY, {
        let second = second.clone();
        move || drop(second.borrow_mut().take())
    });
    *second.borrow_mut() = Some(run_after(DELAY * 2, done));
    pass(DELAY * 3);
    assert_eq!(fired.get(), 0);
    assert_eq!(pending_timer_count(), 0);
}

#[test]
fn a_callback_may_schedule_another() {
    let (fired, done) = counter();
    let next: Rc<RefCell<Option<Timer>>> = Rc::new(RefCell::new(None));
    let _first = run_after(DELAY, {
        let next = next.clone();
        move || *next.borrow_mut() = Some(run_after(Duration::ZERO, done))
    });
    pass(DELAY);
    assert_eq!(
        fired.get(),
        0,
        "scheduled during the pass, it waits for the next"
    );
    fire_timers();
    assert_eq!(fired.get(), 1);
}

#[test]
fn callbacks_run_in_one_batch() {
    let value = signal(0);
    let runs = Rc::new(Cell::new(0));
    effect({
        let runs = runs.clone();
        move || {
            value.get();
            runs.set(runs.get() + 1);
        }
    });
    let before = runs.get();
    let _a = run_after(DELAY, move || value.set(1));
    let _b = run_after(DELAY, move || value.set(2));
    pass(DELAY);
    assert_eq!(runs.get(), before + 1);
    assert_eq!(value.peek(), 2);
}

#[test]
fn a_callback_runs_in_the_surface_it_was_scheduled_from() {
    let entered = Rc::new(Cell::new(None::<SurfaceHandle>));
    set_surface_enter_hook({
        let entered = entered.clone();
        move |surface, run| {
            entered.set(surface);
            let previous = set_current_surface(surface);
            run();
            set_current_surface(previous);
        }
    });
    let previous = set_current_surface(Some(handle(7)));
    let seen = Rc::new(Cell::new(None::<SurfaceHandle>));
    let _timer = run_after(DELAY, {
        let seen = seen.clone();
        move || seen.set(current_surface())
    });
    set_current_surface(previous);

    pass(DELAY);
    assert_eq!(seen.get(), Some(handle(7)));
    assert_eq!(entered.get(), Some(handle(7)));
}

#[test]
fn canceling_a_surface_cancels_only_its_timers() {
    let (mine, done) = counter();
    let previous = set_current_surface(Some(handle(3)));
    let _mine = run_after(DELAY, done);
    set_current_surface(previous);
    let (theirs, done) = counter();
    let _theirs = run_after(DELAY, done);

    cancel_timers_for(handle(3));
    pass(DELAY);
    assert_eq!((mine.get(), theirs.get()), (0, 1));
}

#[test]
fn a_surface_s_clock_moves_its_own_waits_and_what_it_times_alone() {
    let on = |surface: u64, run: &dyn Fn()| {
        let previous = set_current_surface(Some(handle(surface)));
        run();
        set_current_surface(previous);
    };
    let (mine, mine_done) = counter();
    let (theirs, theirs_done) = counter();
    let mine_done = RefCell::new(Some(mine_done));
    let theirs_done = RefCell::new(Some(theirs_done));
    let timers = RefCell::new(Vec::new());
    on(11, &|| {
        let done = mine_done.take().expect("once");
        timers.borrow_mut().push(run_after(DELAY, done));
    });
    on(12, &|| {
        let done = theirs_done.take().expect("once");
        timers.borrow_mut().push(run_after(DELAY, done));
    });
    let started = Cell::new(None);
    on(11, &|| started.set(Some(clock_now())));

    advance_surface_clock(handle(11), DELAY);
    fire_timers();
    assert_eq!(
        (mine.get(), theirs.get()),
        (1, 0),
        "only its own wait came due"
    );

    let timed = Cell::new(Duration::ZERO);
    on(11, &|| {
        timed.set(clock_now().duration_since(started.get().expect("read")));
    });
    assert_eq!(
        timed.get(),
        DELAY,
        "a gesture on it is timed with what it moved"
    );
    let elsewhere = Cell::new(Duration::ZERO);
    on(12, &|| {
        elsewhere.set(clock_now().duration_since(started.get().expect("read")));
    });
    assert_eq!(
        elsewhere.get(),
        Duration::ZERO,
        "and one on another surface is not"
    );

    cancel_timers_for(handle(11));
    let after = Cell::new(Duration::ZERO);
    on(11, &|| {
        after.set(clock_now().duration_since(started.get().expect("read")));
    });
    assert_eq!(
        after.get(),
        Duration::ZERO,
        "a torn down surface's clock is the thread's again"
    );
}

#[test]
fn a_surface_shown_inside_another_follows_its_clock_and_moves_it_nowhere() {
    let (outer, inner) = (handle(21), handle(22));
    crate::clock::nest_surface_clock(inner, outer);
    let on = |surface, run: &dyn Fn() -> Timer| {
        let previous = set_current_surface(Some(surface));
        let timer = run();
        set_current_surface(previous);
        timer
    };
    let _outer = on(outer, &|| run_after(DELAY * 3, || {}));
    let _inner = on(inner, &|| run_after(DELAY * 2, || {}));

    assert_eq!(next_timer_in(outer), Some(DELAY * 2), "one inside counts");
    assert_eq!(next_timer_in(inner), Some(DELAY * 2));
    assert_eq!(next_timer_in(handle(23)), None);

    advance_surface_clock(outer, DELAY);
    assert_eq!(next_timer_in(inner), Some(DELAY));
    advance_surface_clock(inner, DELAY);
    assert_eq!(next_timer_in(inner), Some(Duration::ZERO), "it is due");

    cancel_timers_for(inner);
    assert_eq!(next_timer_in(outer), Some(DELAY * 2), "its own stands");
}

struct DropFlag(Rc<Cell<bool>>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

/// A pending timer's callback is code of the build that scheduled it, so releasing the thread before that build is unloaded drops it, whoever still holds the handle.
#[test]
fn releasing_a_thread_drops_the_callbacks_of_its_pending_timers() {
    std::thread::spawn(|| {
        let dropped = Rc::new(Cell::new(false));
        let flag = DropFlag(dropped.clone());
        let timer = run_after(DELAY, move || drop(flag));
        assert!(timer.is_pending());
        crate::thread_exit::release_thread();
        assert!(dropped.get());
        assert!(!timer.is_pending());
        assert_eq!(next_timer_due(), None);
    })
    .join()
    .unwrap();
}

/// A surface's timers are canceled with it, but one that is torn down some other way still has no world to run them in, and the active one is another surface's.
#[test]
fn a_disposed_surfaces_timer_never_fires() {
    let (fired, done) = counter();
    let previous = set_current_surface(Some(handle(5)));
    let timer = run_after(DELAY, done);
    set_current_surface(previous);

    crate::dispose_surface(handle(5));
    pass(DELAY);
    assert_eq!(fired.get(), 0);
    assert!(!timer.is_pending(), "its callback is dropped once due");
}

#[test]
fn a_delay_too_long_to_reach_never_comes_due_and_the_loop_does_not_wait_for_it() {
    let (fired, done) = counter();
    let timer = run_after(Duration::MAX, done);

    assert!(timer.is_pending());
    assert_eq!(next_timer_due(), None);
    pass(DELAY * 4);
    assert_eq!(fired.get(), 0);
    assert!(timer.is_pending());
}

#[test]
fn a_timer_that_never_comes_due_does_not_hide_one_that_does() {
    let (never, never_done) = counter();
    let (soon, soon_done) = counter();
    let _unreachable = run_after(Duration::MAX, never_done);
    let _reachable = run_after(DELAY, soon_done);

    assert!(next_timer_due().is_some());
    pass(DELAY);
    assert_eq!((never.get(), soon.get()), (0, 1));
}

#[test]
fn pausing_and_resuming_a_wait_too_long_to_reach_does_not_panic_or_fire() {
    let (fired, done) = counter();
    let timer = run_after(Duration::MAX, done);

    timer.pause();
    assert!(timer.is_paused());
    timer.resume();
    assert!(!timer.is_paused());
    assert_eq!(next_timer_due(), None);
    pass(DELAY);
    assert_eq!(fired.get(), 0);
}

fn handle(id: u64) -> SurfaceHandle {
    SurfaceHandle::from_raw(NonZeroU64::new(id).expect("a surface id counts from one"))
}

#[test]
fn a_timer_reads_what_its_component_provides() {
    let component = owner_scope();
    provide_context(41u32);
    let read = Rc::new(Cell::new(None));
    let sink = Rc::clone(&read);
    let _timer = run_after(DELAY, move || {
        sink.set(with_context(|value: &u32| *value));
    });
    drop(component);

    let _elsewhere = owner_scope();
    provide_context(7u32);
    pass(DELAY);

    assert_eq!(read.get(), Some(41));
}

#[test]
fn a_timer_kept_past_its_component_still_fires_and_what_it_makes_belongs_to_no_bystander() {
    let component = owner_scope();
    let made: Rc<Cell<Option<crate::RwSignal<u32>>>> = Rc::default();
    let sink = Rc::clone(&made);
    let _timer = run_after(DELAY, move || sink.set(Some(signal(1u32))));
    let gone = component.id();
    drop(component);
    dispose_owner(gone);

    let bystander = owner_scope();
    let around = bystander.id();
    pass(DELAY);
    drop(bystander);
    dispose_owner(around);

    let made = made.get().expect("it fired while its handle was kept");
    assert!(made.is_alive());
}

#[test]
#[should_panic(expected = "after its storage was freed")]
fn a_timer_kept_past_its_component_that_writes_its_state_is_a_lifetime_error() {
    let component = owner_scope();
    let open = signal(true);
    let _timer = run_after(DELAY, move || open.set(false));
    let gone = component.id();
    drop(component);
    dispose_owner(gone);

    pass(DELAY);
}

#[test]
fn a_timer_kept_across_a_reset_runtime_belongs_to_none_of_the_new_one_s_owners() {
    let component = owner_scope();
    let read = Rc::new(Cell::new(Some(0)));
    let sink = Rc::clone(&read);
    let _timer = run_after(DELAY, move || {
        sink.set(with_context(|value: &u32| *value));
    });
    drop(component);
    crate::reset_runtime();

    let stranger = owner_scope();
    provide_context(7u32);
    drop(stranger);
    pass(DELAY);

    assert_eq!(read.get(), None);
}

#[test]
fn a_wait_set_from_another_window_for_a_page_outlives_that_window() {
    let (fired, done) = counter();
    let page = crate::owner_scope();
    let previous = set_current_surface(Some(handle(3)));
    let _timer = crate::with_owner(Some(page.id()), || run_after(DELAY, done));
    set_current_surface(previous);

    cancel_timers_for(handle(3));
    pass(DELAY);
    assert_eq!(fired.get(), 1);
}

#[test]
fn a_timer_that_panics_is_answered_for_as_its_component_s_effects_are_and_stops_no_other() {
    let caught = Rc::new(RefCell::new(Vec::new()));
    let component = owner_scope();
    let sink = Rc::clone(&caught);
    set_panic_catch(
        component.id(),
        Some(PanicCatch::Handle(Rc::new(move |payload| {
            sink.borrow_mut()
                .extend(payload.downcast_ref::<&str>().copied());
            Ok(())
        }))),
    );
    let _broken = run_after(DELAY, || panic!("the wait"));
    drop(component);
    let (fired, done) = counter();
    let _after = run_after(DELAY * 2, done);

    pass(DELAY * 2);

    assert_eq!(*caught.borrow(), ["the wait"]);
    assert_eq!(fired.get(), 1);
}

/// A page that answers for what fails below it, holding a wait each of its rows sets: `wait` is handed the page.
fn caught_from_a_row(wait: impl FnOnce(OwnerId) -> Timer) -> Vec<&'static str> {
    let caught = Rc::new(RefCell::new(Vec::new()));
    let boundary = owner_scope();
    let sink = Rc::clone(&caught);
    set_panic_catch(
        boundary.id(),
        Some(PanicCatch::Handle(Rc::new(move |payload| {
            sink.borrow_mut().push(match payload.downcast_ref() {
                Some(&said) => said,
                None => "a write to what is gone",
            });
            Ok(())
        }))),
    );
    let page = owner_scope();
    let row = owner_scope();
    let _held = wait(page.id());
    let ids = [row.id(), page.id()];
    drop(row);
    drop(page);
    drop(boundary);

    dispose_owner(ids[0]);
    pass(DELAY);
    dispose_owner(ids[1]);
    pass(DELAY);
    caught.take()
}

#[test]
fn a_timer_that_panics_once_its_row_is_gone_is_answered_for_above_the_row() {
    let written = caught_from_a_row(|_| {
        let state = signal(0);
        run_after(DELAY, move || state.set(1))
    });
    assert_eq!(written, ["a write to what is gone"]);

    let after_the_page = caught_from_a_row(|_| run_after(DELAY * 2, || panic!("the wait")));
    assert_eq!(after_the_page, ["the wait"]);
}

#[test]
fn a_timer_that_disposes_what_is_left_above_its_row_and_panics_is_answered_for_above_that() {
    let caught = caught_from_a_row(|page| {
        run_after(DELAY, move || {
            dispose_owner(page);
            panic!("the wait")
        })
    });
    assert_eq!(caught, ["the wait"]);
}

#[test]
fn a_timer_s_panic_nobody_answers_for_reaches_whoever_fires_once_every_one_due_has_run() {
    let _first = run_after(DELAY, || panic!("the first"));
    let (fired, done) = counter();
    let _between = run_after(DELAY * 2, done);
    let _second = run_after(DELAY * 3, || panic!("the second"));

    let raised = catch_unwind(AssertUnwindSafe(|| pass(DELAY * 3))).expect_err("nobody answered");

    assert_eq!(raised.downcast_ref(), Some(&"the first"));
    assert_eq!(fired.get(), 1);
    assert_eq!(pending_timer_count(), 0);
}
