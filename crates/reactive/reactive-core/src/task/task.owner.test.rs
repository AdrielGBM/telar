use std::cell::{Cell, RefCell};
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use web_time::Instant;

use super::tests::serial;
use super::*;
use crate::runtime::set_current_surface;
use crate::{
    OwnerGuard, PanicCatch, dispose_owner, dispose_surface, on_cleanup, owner_scope,
    provide_context, set_panic_catch, signal, with_context, with_owner,
};

const HELD: SurfaceHandle = SurfaceHandle::from_raw(NonZeroU64::MIN);

/// Holds the background work this thread starts, so [`run_work`] says when it runs and nothing waits on another thread.
fn hold_work() {
    set_current_surface(Some(HELD));
    hold_tasks(HELD);
}

fn run_work() {
    run_held_tasks(HELD);
    drain_tasks();
}

#[test]
fn a_completion_reads_what_its_component_provides() {
    hold_work();
    let component = owner_scope();
    provide_context(41u32);
    let read = Rc::new(Cell::new(None));
    let sink = Rc::clone(&read);
    spawn_task(
        || (),
        move |()| sink.set(with_context(|value: &u32| *value)),
    );
    drop(component);

    let _elsewhere = owner_scope();
    provide_context(7u32);
    run_work();

    assert_eq!(read.get(), Some(41));
}

fn dispose(scope: OwnerGuard) {
    let id = scope.id();
    drop(scope);
    dispose_owner(id);
}

/// A count of what a callback was handed, and a callback adding to it that reaches no signal.
fn counting() -> (Rc<Cell<u32>>, impl FnMut(u32) + 'static) {
    let total = Rc::new(Cell::new(0));
    let sink = Rc::clone(&total);
    (total, move |n| sink.set(sink.get() + n))
}

#[test]
fn a_task_whose_component_is_gone_delivers_nothing() {
    hold_work();
    let component = owner_scope();
    let total = signal(0u32);
    let task = spawn_task(|| 7u32, move |value| total.set(value));
    dispose(component);

    assert!(!task.is_pending());
    run_work();
}

#[test]
fn the_work_of_a_task_whose_component_is_gone_still_runs_to_its_end() {
    hold_work();
    let (saved, was_saved) = std::sync::mpsc::channel();
    let component = owner_scope();
    spawn_task(move || saved.send("draft").ok(), |_| {});
    dispose(component);
    run_work();

    assert_eq!(was_saved.try_recv(), Ok("draft"));
}

#[test]
fn a_stream_whose_component_is_gone_is_told_to_stop() {
    hold_work();
    let (total, item) = counting();
    let (stopped, was_stopped) = std::sync::mpsc::channel();
    let component = owner_scope();
    spawn_stream(
        move |out: Emitter<u32>| {
            out.emit(1);
            stopped.send(out.is_canceled()).ok();
        },
        item,
        || unreachable!("it did not reach its end"),
    );
    dispose(component);
    run_work();

    assert_eq!(was_stopped.try_recv(), Ok(true));
    assert_eq!(total.get(), 0);
}

#[test]
fn a_task_started_as_another_is_delivered_ends_with_the_same_component() {
    hold_work();
    let (total, item) = counting();
    let component = owner_scope();
    spawn_task(
        || 1u32,
        move |first| {
            spawn_task(move || first + 1, item);
        },
    );
    let id = component.id();
    drop(component);
    run_work();
    assert_eq!(
        running_tasks()[0].owner,
        Some(id),
        "the second is under way"
    );

    dispose_owner(id);
    assert!(running_tasks().is_empty());
    run_work();
    assert_eq!(total.get(), 0);
}

#[test]
fn work_started_from_a_timer_ends_with_the_component_that_set_the_timer() {
    const DELAY: std::time::Duration = std::time::Duration::from_millis(10);
    hold_work();
    let (total, item) = counting();
    let component = owner_scope();
    let _timer = crate::run_after(DELAY, move || {
        spawn_task(|| 1u32, item);
    });
    let id = component.id();
    drop(component);
    crate::advance_clock(DELAY);
    crate::fire_timers();
    assert_eq!(running_tasks().len(), 1);

    dispose_owner(id);
    run_work();
    assert_eq!(total.get(), 0);
}

#[test]
fn work_started_for_another_component_ends_with_that_one_and_not_its_starter() {
    hold_work();
    let page = owner_scope();
    let row = owner_scope();
    let (total, item) = counting();
    let kept = with_owner(Some(page.id()), || spawn_task(|| 1u32, item));
    dispose(row);
    run_work();
    assert_eq!(total.get(), 1);
    assert!(!kept.is_pending());

    let page_id = page.id();
    let left = with_owner(Some(page_id), || spawn_task(|| (), |()| {}));
    dispose(page);
    assert!(!left.is_pending());
}

#[test]
fn work_started_for_a_component_belongs_to_it_inside_a_detached_call_too() {
    hold_work();
    let page = owner_scope();
    let task = crate::detached(|| with_owner(Some(page.id()), || spawn_task(|| (), |()| {})));
    assert_eq!(running_tasks()[0].owner, Some(page.id()));
    dispose(page);
    assert!(!task.is_pending());
}

#[test]
fn detached_work_outlives_its_starter_and_its_window_and_is_then_delivered_in_the_ambient_world() {
    hold_work();
    let component = owner_scope();
    let delivered = Rc::new(Cell::new(None));
    let sink = Rc::clone(&delivered);
    crate::detached(|| spawn_task(|| (), move |()| sink.set(Some(crate::current_surface()))));
    dispose(component);
    dispose_surface(HELD);
    run_held_tasks(HELD);
    set_current_surface(None);
    drain_tasks();

    assert_eq!(delivered.get(), Some(None));
}

#[test]
fn a_task_a_cleanup_starts_while_its_window_closes_ends_with_the_window() {
    hold_work();
    let _component = owner_scope();
    let (total, item) = counting();
    let started = Rc::new(Cell::new(false));
    let was_started = Rc::clone(&started);
    on_cleanup(move || {
        let task = with_no_scope(|| spawn_task(|| 1u32, item));
        was_started.set(task.is_pending());
    });
    dispose_surface(HELD);

    assert!(started.get());
    assert!(running_tasks().is_empty());
    run_work();
    assert_eq!(total.get(), 0);
}

/// Runs `f` as a teardown the runner starts does: with no scope open around it.
fn with_no_scope<R>(f: impl FnOnce() -> R) -> R {
    crate::runtime::under_owner(None, f)
}

#[test]
fn a_stream_that_disposes_its_own_component_hears_nothing_more() {
    hold_work();
    let (total, mut count) = counting();
    let component = owner_scope();
    let id = component.id();
    let stream = spawn_stream(
        |out: Emitter<u32>| {
            out.emit(1);
            out.emit(1);
        },
        move |n| {
            count(n);
            dispose_owner(id);
        },
        || unreachable!("it did not reach its end"),
    );
    drop(component);
    run_work();

    assert_eq!(total.get(), 1);
    assert!(!stream.is_pending());
}

#[test]
fn what_a_callback_holds_is_dropped_with_its_component_and_may_still_write_its_signals() {
    hold_work();
    let dropped = Rc::new(Cell::new(false));
    let component = owner_scope();
    let held = WritesAsItDrops {
        busy: signal(true),
        dropped: Rc::clone(&dropped),
    };
    spawn_task(|| (), move |()| drop(held));
    dispose(component);

    assert!(dropped.get());
}

#[test]
fn a_task_ended_with_its_owner_says_so_once() {
    hold_work();
    let endings: Rc<std::cell::RefCell<Vec<TaskEnding>>> = Rc::default();
    let sink = Rc::clone(&endings);
    let _registration = observe_tasks(move |event| {
        if let TaskEvent::Ended(_, how) = event {
            sink.borrow_mut().push(*how);
        }
    });
    let component = owner_scope();
    spawn_task(|| (), |()| {});
    dispose(component);
    run_work();

    assert_eq!(*endings.borrow(), [TaskEnding::OwnerGone]);
}

#[test]
fn a_reset_runtime_ends_what_the_owners_before_it_started() {
    hold_work();
    let component = owner_scope();
    let (total, item) = counting();
    let task = spawn_task(|| 1u32, item);
    drop(component);
    crate::reset_runtime();

    assert!(!task.is_pending());
    let _stranger = owner_scope();
    run_work();
    assert_eq!(total.get(), 0);
}

/// Writes `busy` as it is dropped, and says that it was.
struct WritesAsItDrops {
    busy: crate::RwSignal<bool>,
    dropped: Rc<Cell<bool>>,
}

impl Drop for WritesAsItDrops {
    fn drop(&mut self) {
        self.busy.set(false);
        self.dropped.set(true);
    }
}

#[test]
fn what_a_stream_holds_may_write_its_component_s_signals_though_its_own_item_disposed_it() {
    hold_work();
    let dropped = Rc::new(Cell::new(false));
    let component = owner_scope();
    let id = component.id();
    let held = WritesAsItDrops {
        busy: signal(true),
        dropped: Rc::clone(&dropped),
    };
    spawn_stream(
        |out: Emitter<()>| out.emit(()),
        move |()| {
            let _held = &held;
            dispose_owner(id);
        },
        || unreachable!("it did not reach its end"),
    );
    drop(component);
    run_work();

    assert!(dropped.get());
    assert!(running_tasks().is_empty());
}

#[test]
fn work_started_after_its_own_component_was_disposed_is_ended_already() {
    hold_work();
    let component = owner_scope();
    let id = component.id();
    let status = signal(0u32);
    drop(component);

    let task = with_owner(Some(id), || {
        dispose_owner(id);
        spawn_task(|| 1u32, move |value| status.set(value))
    });

    assert!(!task.is_pending());
    run_work();
}

/// Swaps which surface is active and nothing else, as the surface layer does.
fn windows() {
    crate::set_surface_enter_hook(|surface, run| {
        crate::runtime::with_current_surface(surface, run);
    });
}

const PANEL: SurfaceHandle = SurfaceHandle::from_raw(NonZeroU64::new(2).unwrap());

#[test]
fn work_started_from_another_window_for_a_page_arrives_in_the_page_s_own_once_that_one_closed() {
    windows();
    hold_work();
    hold_tasks(PANEL);
    let page = owner_scope();
    let delivered = Rc::new(Cell::new(None));
    let sink = Rc::clone(&delivered);
    crate::enter_surface(Some(PANEL), || {
        with_owner(Some(page.id()), || {
            spawn_task(|| (), move |()| sink.set(Some(current_surface())))
        })
    });
    assert_eq!(running_tasks()[0].surface, Some(HELD));
    dispose_surface(PANEL);
    run_held_tasks(PANEL);
    crate::enter_surface(None, drain_tasks);

    assert_eq!(delivered.get(), Some(Some(HELD)));
}

#[test]
fn whoever_observes_reads_its_own_context_though_a_detached_call_told_it() {
    hold_work();
    let read = Rc::new(Cell::new(None));
    let _registration = {
        let _component = owner_scope();
        provide_context(41u32);
        let sink = Rc::clone(&read);
        observe_tasks(move |_| sink.set(with_context(|value: &u32| *value)))
    };
    crate::detached(|| spawn_task(|| (), |()| {}));

    assert_eq!(read.get(), Some(41));
}

struct StartsAsItDrops;

impl Drop for StartsAsItDrops {
    fn drop(&mut self) {
        spawn_task(
            || (),
            |()| unreachable!("the runtime it was started in is gone"),
        );
    }
}

#[test]
fn a_reset_runtime_ends_what_starts_as_it_goes() {
    hold_work();
    let from_a_callback = StartsAsItDrops;
    spawn_task(|| (), move |()| drop(from_a_callback));
    let _from_a_signal = signal(StartsAsItDrops);
    crate::reset_runtime();

    assert!(running_tasks().is_empty());
    run_work();
}

#[test]
fn whoever_starts_work_as_each_ends_does_not_keep_a_reset_from_ending() {
    hold_work();
    let _registration = observe_tasks(|event| {
        if let TaskEvent::Ended(..) = event {
            spawn_task(|| (), |()| {});
        }
    });
    spawn_task(|| (), |()| {});
    crate::reset_runtime();

    assert!(running_tasks().is_empty());
}

/// Starts one task of each kind as it is dropped, whose work says that it ran.
struct StartsEachAsItDrops(Arc<AtomicUsize>);

impl Drop for StartsEachAsItDrops {
    fn drop(&mut self) {
        let work = || {
            let ran = Arc::clone(&self.0);
            move || {
                ran.fetch_add(1, Ordering::Relaxed);
            }
        };
        let (task, awaited, stream) = (work(), work(), work());
        spawn_task(task, |()| {});
        spawn_future(run_on_worker(move |_| awaited()), |()| {});
        spawn_stream(move |_: Emitter<()>| stream(), |()| {}, || {});
    }
}

fn no_work_runs_of_what_starts_as_everything_ends(end_everything: fn()) {
    let _serial = serial();
    let ran = Arc::new(AtomicUsize::new(0));
    let starts = StartsEachAsItDrops(Arc::clone(&ran));
    spawn_task(|| (), move |()| drop(starts));

    end_everything();

    let deadline = Instant::now() + Duration::from_secs(5);
    while Arc::strong_count(&ran) > 1 {
        assert!(Instant::now() < deadline, "the work was never let go of");
        std::thread::yield_now();
    }
    assert_eq!(ran.load(Ordering::Relaxed), 0);
}

#[test]
fn work_started_as_a_reset_ends_the_rest_never_runs() {
    no_work_runs_of_what_starts_as_everything_ends(crate::reset_runtime);
}

#[test]
fn work_started_as_a_thread_lets_go_of_what_it_holds_never_runs() {
    no_work_runs_of_what_starts_as_everything_ends(crate::thread_exit::release_thread);
}

type Endings = Rc<RefCell<Vec<(TaskId, TaskEnding)>>>;

fn observed_endings() -> (Endings, TaskRegistration) {
    let endings = Endings::default();
    let sink = Rc::clone(&endings);
    let registration = observe_tasks(move |event| {
        if let TaskEvent::Ended(task, how) = event {
            sink.borrow_mut().push((task.id, *how));
        }
    });
    (endings, registration)
}

type Caught = Rc<RefCell<Vec<&'static str>>>;

/// A component inside another, which answers for the panics below it.
fn caught_component() -> (OwnerGuard, OwnerGuard, Caught) {
    let caught = Caught::default();
    let answering = owner_scope();
    let sink = Rc::clone(&caught);
    set_panic_catch(
        answering.id(),
        Some(PanicCatch::Handle(Rc::new(move |payload| {
            sink.borrow_mut().extend(payload.downcast_ref::<&str>());
            Ok(())
        }))),
    );
    let component = owner_scope();
    (answering, component, caught)
}

#[test]
fn a_callback_that_panics_is_answered_for_as_its_component_s_effects_are_and_loses_no_other_result()
{
    hold_work();
    let (told, _registration) = observed_endings();
    let (answering, component, caught) = caught_component();
    let once = spawn_task(|| (), |()| panic!("the result")).id();
    let item = spawn_stream(
        |out| {
            out.emit(());
            out.emit(());
        },
        |()| panic!("the item"),
        || unreachable!("the stream ended as its item panicked"),
    );
    let item = item.id();
    let end = spawn_stream(|_: Emitter<()>| {}, |()| {}, || panic!("the end")).id();
    drop(component);
    drop(answering);
    let (elsewhere, add) = counting();
    let delivered = spawn_task(|| 3, add).id();

    run_work();

    assert_eq!(*caught.borrow(), ["the result", "the item", "the end"]);
    assert_eq!(elsewhere.get(), 3);
    assert_eq!(
        *told.borrow(),
        [
            (once, TaskEnding::CallbackPanicked),
            (item, TaskEnding::CallbackPanicked),
            (end, TaskEnding::CallbackPanicked),
            (delivered, TaskEnding::Delivered),
        ]
    );
}

#[test]
fn what_answers_for_a_callback_s_panic_may_end_the_rest_of_the_component_s_work() {
    hold_work();
    let (told, _registration) = observed_endings();
    let component = owner_scope();
    let id = component.id();
    set_panic_catch(
        id,
        Some(PanicCatch::Handle(Rc::new(move |_| {
            dispose_owner(id);
            Ok(())
        }))),
    );
    let refused = spawn_task(|| (), |()| panic!("the result")).id();
    let (delivered, add) = counting();
    let after = spawn_task(|| 1, add).id();
    drop(component);

    run_work();

    assert_eq!(delivered.get(), 0);
    assert_eq!(
        *told.borrow(),
        [
            (refused, TaskEnding::CallbackPanicked),
            (after, TaskEnding::OwnerGone),
        ]
    );
}

#[test]
fn a_callback_that_disposes_its_own_component_and_panics_is_answered_for_above_it() {
    hold_work();
    let (answering, component, caught) = caught_component();
    let row = owner_scope();
    let (component_id, row_id) = (component.id(), row.id());
    spawn_task(
        || (),
        move |()| {
            dispose_owner(row_id);
            dispose_owner(component_id);
            panic!("the result")
        },
    );
    drop(row);
    drop(component);
    let component = owner_scope();
    let id = component.id();
    spawn_stream(
        |out| out.emit(()),
        move |()| {
            dispose_owner(id);
            panic!("the item")
        },
        || {},
    );
    drop(component);
    drop(answering);

    run_work();

    assert_eq!(*caught.borrow(), ["the result", "the item"]);
}

#[test]
fn a_panic_nobody_answers_for_reaches_whoever_drains_once_every_result_is_delivered() {
    hold_work();
    spawn_task(|| (), |()| panic!("the first"));
    let (delivered, add) = counting();
    spawn_task(|| 1, add);
    spawn_task(|| (), |()| panic!("the second"));

    let raised = catch_unwind(AssertUnwindSafe(run_work)).expect_err("nobody answered for it");

    assert_eq!(raised.downcast_ref(), Some(&"the first"));
    assert_eq!(delivered.get(), 1);
}

#[test]
fn a_cleanup_that_drains_delivers_nothing_to_the_component_going_away() {
    hold_work();
    let endings: Rc<RefCell<Vec<TaskEnding>>> = Rc::default();
    let sink = Rc::clone(&endings);
    let _registration = observe_tasks(move |event| {
        if let TaskEvent::Ended(_, how) = event {
            sink.borrow_mut().push(*how);
        }
    });
    let component = owner_scope();
    let (total, item) = counting();
    spawn_task(|| 3u32, item);
    on_cleanup(drain_tasks);
    run_held_tasks(HELD);
    dispose(component);

    assert_eq!(total.get(), 0);
    assert_eq!(*endings.borrow(), [TaskEnding::OwnerGone]);
}
