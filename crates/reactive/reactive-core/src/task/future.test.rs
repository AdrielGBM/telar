use std::cell::{Cell, RefCell};
use std::future::{Future, pending, poll_fn};
use std::num::NonZeroU64;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::Duration;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::runtime::{SurfaceHandle, set_surface_enter_hook, with_current_surface};
use crate::task::tests::serial;
use crate::{
    OwnerGuard, TaskKind, Unanswered, advance_clock, advance_surface_clock, answer,
    cancel_timers_for, detached, dispose_owner, dispose_surface, drain_tasks, enter_surface,
    fire_timers, hold_tasks, owner_scope, provide_context, release_tasks, reset_tasks,
    run_held_tasks, run_on_worker, running_tasks, set_task_waker, wait, with_context,
};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

const ONE: SurfaceHandle = SurfaceHandle::from_raw(NonZeroU64::MIN);
const OTHER: SurfaceHandle = SurfaceHandle::from_raw(NonZeroU64::MAX);

fn surfaces_enter() {
    set_surface_enter_hook(|surface, run| with_current_surface(surface, run));
}

fn dispose(scope: OwnerGuard) {
    let id = scope.id();
    drop(scope);
    dispose_owner(id);
}

/// What was delivered, and what delivers to it.
fn delivered<T: 'static>() -> (Rc<RefCell<Vec<T>>>, impl Fn(T) + Clone + 'static) {
    let got: Rc<RefCell<Vec<T>>> = Rc::default();
    let sink = Rc::clone(&got);
    (got, move |value| sink.borrow_mut().push(value))
}

/// Says that it was dropped, asking the registry a question as it is.
struct Held(Rc<Cell<bool>>);

impl Drop for Held {
    fn drop(&mut self) {
        running_tasks();
        self.0.set(true);
    }
}

/// A future that never ends, and whether it is still there.
fn endless() -> (Rc<Cell<bool>>, impl Future<Output = ()> + 'static) {
    let dropped = Rc::new(Cell::new(false));
    let held = Held(Rc::clone(&dropped));
    (dropped, async move {
        let _held = held;
        pending::<()>().await;
    })
}

#[test]
fn a_future_is_polled_on_the_next_turn_and_answers_there() {
    let _serial = serial();
    let (got, deliver) = delivered();
    let task = spawn_future(async { 7 }, deliver);
    assert!(got.borrow().is_empty());
    assert_eq!(running_tasks()[0].kind, TaskKind::Future);

    drain_tasks();
    assert_eq!(*got.borrow(), [7]);
    assert!(!task.is_pending());
}

#[test]
fn starting_a_future_and_answering_one_wake_the_loop() {
    let _serial = serial();
    let woken = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&woken);
    let here = std::thread::current().id();
    // The waker is the process's, so the tests beside this one wake it as well, each on its own thread.
    set_task_waker(move || {
        if std::thread::current().id() == here {
            counted.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (got, deliver) = delivered();
    let (sender, answered) = answer();
    spawn_future(answered, deliver);
    assert_eq!(woken.swap(0, Ordering::Relaxed), 1);
    drain_tasks();
    assert_eq!(woken.load(Ordering::Relaxed), 0);

    sender.send(3);
    assert_eq!(woken.load(Ordering::Relaxed), 1);
    drain_tasks();
    assert_eq!(*got.borrow(), [Ok(3)]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_answer_from_another_thread_arrives_on_this_one() {
    let _serial = serial();
    let (got, deliver) = delivered();
    let (sender, answered) = answer();
    spawn_future(answered, deliver);
    drain_tasks();
    std::thread::spawn(move || sender.send("sent"))
        .join()
        .expect("another thread answers");
    drain_tasks();
    assert_eq!(*got.borrow(), [Ok("sent")]);
}

#[test]
fn an_answer_whose_sender_was_dropped_says_so() {
    let _serial = serial();
    let (got, deliver) = delivered();
    let (sender, answered) = answer::<u8>();
    spawn_future(answered, deliver);
    drain_tasks();
    drop(sender);
    drain_tasks();
    assert_eq!(*got.borrow(), [Err(Unanswered)]);
}

#[test]
fn ending_a_task_drops_its_future() {
    let _serial = serial();
    let (dropped, future) = endless();
    let task = spawn_future(future, |()| {});
    drain_tasks();
    assert!(!dropped.get());
    task.cancel();
    assert!(dropped.get());

    let (dropped, future) = endless();
    let component = owner_scope();
    spawn_future(future, |()| {});
    drain_tasks();
    dispose(component);
    assert!(dropped.get());

    let (dropped, future) = endless();
    detached(|| spawn_future(future, |()| {}));
    reset_tasks();
    assert!(dropped.get());
    assert!(running_tasks().is_empty());
}

#[test]
fn a_future_that_ends_its_own_task_answers_nothing() {
    let _serial = serial();
    let (got, deliver) = delivered();
    let slot: Rc<Cell<Option<Task>>> = Rc::default();
    let own = Rc::clone(&slot);
    let task = spawn_future(
        async move { own.take().expect("its own task").cancel() },
        deliver,
    );
    slot.set(Some(task));
    drain_tasks();
    assert!(got.borrow().is_empty());
    assert!(!task.is_pending());
}

#[test]
fn a_future_that_wakes_itself_waits_for_the_next_turn() {
    let _serial = serial();
    let polls = Rc::new(Cell::new(0));
    let counted = Rc::clone(&polls);
    let task = spawn_future(
        poll_fn(move |context| {
            counted.set(counted.get() + 1);
            context.waker().wake_by_ref();
            context.waker().wake_by_ref();
            Poll::<()>::Pending
        }),
        |()| {},
    );
    for turn in 1..4 {
        drain_tasks();
        assert_eq!(polls.get(), turn);
    }
    task.cancel();
}

#[test]
fn a_future_that_drains_the_tasks_is_not_polled_inside_itself() {
    let _serial = serial();
    let polls = Rc::new(Cell::new(0));
    let counted = Rc::clone(&polls);
    let (got, deliver) = delivered();
    spawn_future(
        poll_fn(move |context| {
            counted.set(counted.get() + 1);
            if counted.get() > 1 {
                return Poll::Ready(counted.get());
            }
            context.waker().wake_by_ref();
            drain_tasks();
            assert_eq!(counted.get(), 1);
            Poll::Pending
        }),
        deliver,
    );
    drain_tasks();
    drain_tasks();
    assert_eq!(*got.borrow(), [2]);
}

#[test]
fn a_future_and_its_answer_read_what_their_component_provides() {
    let _serial = serial();
    let read = || with_context(|value: &u32| *value);
    let (got, deliver) = delivered();
    let component = owner_scope();
    provide_context(41u32);
    spawn_future(async move { read() }, move |polled| {
        deliver((polled, read()))
    });
    drop(component);

    let _elsewhere = owner_scope();
    provide_context(7u32);
    drain_tasks();
    assert_eq!(*got.borrow(), [(Some(41), Some(41))]);
}

#[test]
fn the_futures_of_a_held_surface_wait_until_its_work_is_run() {
    let _serial = serial();
    surfaces_enter();
    hold_tasks(ONE);
    let (got, deliver) = delivered();
    let (held, unheld) = (deliver.clone(), deliver);
    enter_surface(Some(ONE), || {
        let steps = async {
            let first = run_on_worker(|_| 1).await;
            first + run_on_worker(|_| 2).await
        };
        spawn_future(steps, move |sum| held(("held", sum)))
    });
    enter_surface(Some(OTHER), || {
        spawn_future(async { 5 }, move |n| unheld(("unheld", n)))
    });

    drain_tasks();
    assert_eq!(*got.borrow(), [("unheld", 5)]);
    assert!(!run_held_tasks(OTHER));
    assert!(run_held_tasks(ONE), "each step starts the next");
    assert_eq!(*got.borrow(), [("unheld", 5), ("held", 3)]);
    assert!(!run_held_tasks(ONE));
    release_tasks(ONE);
}

#[test]
fn a_held_future_that_ended_leaves_nothing_to_run() {
    let _serial = serial();
    surfaces_enter();
    hold_tasks(ONE);
    let task = enter_surface(Some(ONE), || spawn_future(async {}, |()| {}));
    task.cancel();
    assert!(!run_held_tasks(ONE));
    release_tasks(ONE);
}

#[test]
fn a_future_woken_while_its_surface_is_held_goes_on_once_released() {
    let _serial = serial();
    surfaces_enter();
    let (got, deliver) = delivered();
    let (sender, answered) = answer();
    enter_surface(Some(ONE), || spawn_future(answered, deliver));
    drain_tasks();
    hold_tasks(ONE);
    sender.send(1);
    drain_tasks();
    assert!(got.borrow().is_empty());
    release_tasks(ONE);
    drain_tasks();
    assert_eq!(*got.borrow(), [Ok(1)]);
}

#[test]
fn pieces_arriving_faster_than_the_turns_are_taken_together() {
    const PIECES: usize = 1000;
    const PER_TURN: usize = 100;
    let _serial = serial();
    let arrived: Arc<Mutex<(Vec<usize>, Option<Waker>)>> = Arc::default();
    let gathered = Arc::clone(&arrived);
    let taken = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&taken);
    let task = spawn_future(
        poll_fn(move |context| {
            let mut gathered = gathered.lock().unwrap();
            let mut taken = sink.borrow_mut();
            taken.append(&mut gathered.0);
            gathered.1 = Some(context.waker().clone());
            match taken.len() {
                PIECES => Poll::Ready(()),
                _ => Poll::Pending,
            }
        }),
        |()| {},
    );
    drain_tasks();
    for piece in 0..PIECES {
        let mut arrived = arrived.lock().unwrap();
        arrived.0.push(piece);
        arrived.1.as_ref().expect("it was polled").wake_by_ref();
        drop(arrived);
        if (piece + 1) % PER_TURN == 0 {
            drain_tasks();
            assert_eq!(taken.borrow().len(), piece + 1);
        }
    }
    assert!(taken.borrow().iter().copied().eq(0..PIECES));
    assert!(!task.is_pending());
}

#[test]
fn work_given_up_before_a_worker_takes_it_never_runs() {
    let _serial = serial();
    surfaces_enter();
    hold_tasks(ONE);
    let ran = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&ran);
    enter_surface(Some(ONE), || {
        drop(run_on_worker(move |_| {
            counted.fetch_add(1, Ordering::Relaxed)
        }));
    });
    assert!(run_held_tasks(ONE));
    assert_eq!(ran.load(Ordering::Relaxed), 0);
    release_tasks(ONE);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn work_under_way_is_told_that_its_task_ended() {
    let _serial = serial();
    let stops_when_told = |end: fn(Task)| {
        let (started, has_started) = std::sync::mpsc::channel();
        let (stopped, has_stopped) = std::sync::mpsc::channel();
        let work = run_on_worker(move |canceled| {
            started.send(()).ok();
            while !canceled.is_canceled() {
                std::thread::yield_now();
            }
            stopped.send(()).ok();
        });
        let task = spawn_future(work, |()| unreachable!("it was given up"));
        has_started.recv().expect("the work starts");
        end(task);
        has_stopped.recv().expect("the work stops");
    };
    stops_when_told(Task::cancel);
    stops_when_told(|_| reset_tasks());
}

#[test]
fn a_wait_passes_with_the_clock_from_where_it_was_made() {
    let _serial = serial();
    let (got, deliver) = delivered();
    let first = wait(Duration::from_secs(2));
    advance_clock(Duration::from_secs(1));
    spawn_future(first, deliver);
    drain_tasks();
    advance_clock(Duration::from_millis(999));
    fire_timers();
    drain_tasks();
    assert!(got.borrow().is_empty());

    advance_clock(Duration::from_millis(1));
    fire_timers();
    drain_tasks();
    assert_eq!(*got.borrow(), [()]);
}

#[test]
fn a_wait_follows_the_clock_of_its_surface_and_outlives_it_when_detached() {
    let _serial = serial();
    surfaces_enter();
    let (got, deliver) = delivered();
    let start = |name: &'static str| {
        let deliver = deliver.clone();
        let waits = async {
            wait(Duration::from_secs(1)).await;
            wait(Duration::from_secs(1)).await;
        };
        detached(|| spawn_future(waits, move |()| deliver(name)))
    };
    enter_surface(Some(ONE), || start("one"));
    enter_surface(Some(OTHER), || start("other"));
    let turn = || {
        fire_timers();
        drain_tasks();
    };
    turn();
    for _ in 0..2 {
        advance_surface_clock(OTHER, Duration::from_secs(1));
        turn();
    }
    assert_eq!(*got.borrow(), ["other"]);

    cancel_timers_for(ONE);
    dispose_surface(ONE);
    turn();
    for _ in 0..2 {
        advance_clock(Duration::from_secs(1));
        turn();
    }
    assert_eq!(*got.borrow(), ["other", "one"]);
}

#[cfg(not(target_arch = "wasm32"))]
mod panics {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use crate::{PanicCatch, set_panic_catch, spawn_task};

    fn raised(turn: impl FnOnce()) -> Option<&'static str> {
        let raised = catch_unwind(AssertUnwindSafe(turn)).err();
        raised.and_then(|payload| payload.downcast_ref::<&'static str>().copied())
    }

    #[test]
    fn a_panic_in_a_future_ends_its_task_and_no_other() {
        let _serial = serial();
        let (got, deliver) = delivered();
        let broken = spawn_future(async { panic!("polled") }, |()| {});
        spawn_future(async { 1 }, deliver);
        assert_eq!(raised(drain_tasks), Some("polled"));
        assert!(!broken.is_pending());
        assert_eq!(*got.borrow(), [1]);
    }

    #[test]
    fn a_panic_in_the_work_is_raised_where_it_is_awaited() {
        let _serial = serial();
        surfaces_enter();
        hold_tasks(ONE);
        let task = enter_surface(Some(ONE), || {
            let work = run_on_worker(|_| panic!("the work"));
            spawn_future(work, |()| unreachable!("it answers nothing"))
        });
        assert_eq!(raised(|| assert!(run_held_tasks(ONE))), Some("the work"));
        assert!(!task.is_pending());
        release_tasks(ONE);
    }

    #[test]
    fn a_panic_in_held_work_leaves_the_futures_beside_it_every_step_they_have() {
        let _serial = serial();
        surfaces_enter();
        hold_tasks(ONE);
        let (got, deliver) = delivered();
        enter_surface(Some(ONE), || {
            spawn_task(|| panic!("the first"), |()| {});
            spawn_future(async { panic!("the second") }, |()| {});
            let steps = async {
                let first = run_on_worker(|_| 1).await;
                first + run_on_worker(|_| 2).await
            };
            spawn_future(steps, deliver);
        });
        assert_eq!(raised(|| assert!(run_held_tasks(ONE))), Some("the first"));
        assert_eq!(*got.borrow(), [3]);
        release_tasks(ONE);
    }

    #[test]
    fn a_future_that_runs_the_held_work_itself_goes_on_though_some_of_it_panics() {
        let _serial = serial();
        surfaces_enter();
        hold_tasks(ONE);
        let (got, deliver) = delivered();
        let mut polls = 0;
        let runs_the_rest = poll_fn(move |context| {
            polls += 1;
            if polls == 2 {
                return Poll::Ready(raised(drain_tasks));
            }
            context.waker().wake_by_ref();
            spawn_task(|| panic!("beside it"), |()| {});
            assert_eq!(raised(|| assert!(run_held_tasks(ONE))), Some("beside it"));
            Poll::Pending
        });
        enter_surface(Some(ONE), || spawn_future(runs_the_rest, deliver));
        assert!(run_held_tasks(ONE));
        assert_eq!(*got.borrow(), [None]);
        release_tasks(ONE);
    }

    #[test]
    fn a_panic_in_a_future_goes_to_the_catch_above_its_component() {
        let _serial = serial();
        let caught = Rc::new(Cell::new(0));
        let counted = Rc::clone(&caught);
        let boundary = owner_scope();
        set_panic_catch(
            boundary.id(),
            Some(PanicCatch::Handle(Rc::new(move |_| {
                counted.set(counted.get() + 1);
                Ok(())
            }))),
        );
        let component = owner_scope();
        spawn_future(async { panic!("polled") }, |()| {});
        drop(component);
        drop(boundary);
        assert_eq!(raised(drain_tasks), None);
        assert_eq!(caught.get(), 1);
    }
}
