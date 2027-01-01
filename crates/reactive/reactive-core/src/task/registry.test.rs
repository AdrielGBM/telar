use std::cell::{Cell, RefCell};
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use super::*;
use crate::runtime::set_current_surface;
use crate::{
    Emitter, advance_clock, drain_tasks, hold_tasks, run_held_tasks, spawn_future, spawn_stream,
    spawn_task,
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

fn outcome_of<R>(f: impl FnOnce() -> R) -> std::thread::Result<R> {
    catch_unwind(AssertUnwindSafe(f))
}

type Told = Rc<RefCell<Vec<TaskEvent>>>;

fn observed() -> (Told, TaskRegistration) {
    let told = Told::default();
    let sink = Rc::clone(&told);
    let registration = observe_tasks(move |event| sink.borrow_mut().push(*event));
    (told, registration)
}

fn endings(told: &Told) -> Vec<(TaskId, TaskEnding)> {
    told.borrow()
        .iter()
        .filter_map(|event| match event {
            TaskEvent::Ended(task, how) => Some((task.id, *how)),
            _ => None,
        })
        .collect()
}

fn done(told: &Told, id: TaskId) -> bool {
    told.borrow().contains(&TaskEvent::WorkerDone(id))
}

#[test]
fn a_running_task_says_what_started_it_how_and_when() {
    hold_work();
    let first = thread_clock_now();
    let task = spawn_task(|| (), |()| {});
    let at = line!() - 1;
    advance_clock(Duration::from_secs(3));
    let future = spawn_future(async {}, |()| {}).named("ask");
    let elsewhere = running_tasks()[0].origin.at;
    let stream = spawn_stream(|_: Emitter<()>| {}, |()| {}, || {}).with_origin(elsewhere);

    let running = running_tasks();
    let said: Vec<_> = running
        .iter()
        .map(|task| (task.id, task.kind, task.origin.name))
        .collect();
    assert_eq!(
        said,
        [
            (task.id(), TaskKind::Task, None),
            (future.id(), TaskKind::Future, Some("ask")),
            (stream.id(), TaskKind::Stream, None),
        ]
    );
    assert_eq!(running[0].origin.at.file(), file!());
    assert_eq!(running[0].origin.at.line(), at);
    assert_eq!(running[0].started, first);
    assert_eq!(running[1].started, first + Duration::from_secs(3));
    assert_eq!(running[2].origin.at, elsewhere);
    assert_eq!(running[2].surface, Some(HELD));
}

#[test]
fn what_a_task_is_said_to_be_once_it_runs_is_told_as_it_is_said() {
    hold_work();
    let (told, _registration) = observed();
    let elsewhere = Location::caller();
    let task = spawn_task(|| (), |()| {}).named("save");
    let at = running_tasks()[0].origin.at;
    task.with_origin(elsewhere);
    let said: Vec<_> = told
        .borrow()
        .iter()
        .filter_map(|event| match event {
            TaskEvent::Described(task) => Some((task.id, task.origin.name, task.origin.at)),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            (task.id(), Some("save"), at),
            (task.id(), Some("save"), elsewhere),
        ]
    );

    task.cancel();
    let before = told.borrow().len();
    task.named("late");
    assert_eq!(
        told.borrow().len(),
        before,
        "one that ended is said no more"
    );
}

#[test]
fn a_running_stream_counts_what_it_has_delivered() {
    hold_work();
    let kept: Rc<RefCell<Option<Emitter<u8>>>> = Rc::default();
    let (send, receive) = std::sync::mpsc::channel();
    let _stream = spawn_stream(
        move |out| {
            out.emit(1u8);
            out.emit(2);
            send.send(out).ok();
        },
        |_| {},
        || {},
    );
    run_work();
    kept.replace(receive.recv().ok());
    assert_eq!(running_tasks()[0].delivered, 2);
}

#[test]
fn each_way_a_task_ends_is_told_once() {
    hold_work();
    let (told, _registration) = observed();
    let delivered = spawn_task(|| 1, |_| {}).id();
    let answered = spawn_future(async {}, |()| {}).id();
    let ran = spawn_stream(|out| out.emit(1), |_| {}, || {}).id();
    let canceled = spawn_task(|| (), |()| {});
    let canceled = (canceled.id(), canceled.cancel()).0;
    let refused = spawn_task(|| (), |()| panic!("the callback"));
    let refused = refused.id();
    assert!(outcome_of(run_work).is_err());

    let broken = spawn_task(|| panic!("the work"), |()| {}).id();
    outcome_of(|| run_held_tasks(HELD)).ok();
    drain_tasks();
    let unpolled = spawn_future(async { panic!("the future") }, |()| {}).id();
    assert!(outcome_of(run_work).is_err());

    assert_eq!(
        endings(&told),
        [
            (canceled, TaskEnding::Canceled),
            (answered, TaskEnding::Delivered),
            (delivered, TaskEnding::Delivered),
            (ran, TaskEnding::Delivered),
            (refused, TaskEnding::CallbackPanicked),
            (broken, TaskEnding::WorkPanicked),
            (unpolled, TaskEnding::WorkPanicked),
        ]
    );
    assert!(running_tasks().is_empty());
}

#[test]
fn a_canceled_task_whose_work_still_runs_says_so_until_it_is_done() {
    hold_work();
    let (told, _registration) = observed();
    let task = spawn_task(|| (), |()| {});
    let id = task.id();
    task.cancel();
    drain_tasks();
    assert_eq!(endings(&told), [(id, TaskEnding::Canceled)]);
    assert!(!done(&told, id), "its work has not run yet");

    run_work();
    assert!(done(&told, id));
    assert_eq!(endings(&told).len(), 1, "and it ends no second time");
}

#[test]
fn canceling_by_id_does_what_canceling_by_its_handle_does() {
    let stopped = |cancel: fn(crate::Task)| {
        hold_work();
        let (seen, slot) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(None)));
        let (counted, own) = (Rc::clone(&seen), Rc::clone(&slot));
        let stream = spawn_stream(
            |out| {
                out.emit(1);
                out.emit(2);
            },
            move |n| {
                counted.set(counted.get() + n);
                if let Some(stream) = own.take() {
                    cancel(stream);
                }
            },
            || unreachable!("a canceled stream does not reach its end"),
        );
        slot.replace(Some(stream));
        run_work();
        (seen.get(), running_tasks().len())
    };
    assert_eq!(stopped(crate::Task::cancel), (1, 0));
    assert_eq!(stopped(|stream| assert!(cancel_task(stream.id()))), (1, 0));
    assert!(!cancel_task(spawn_and_cancel()), "it was not running");
}

fn spawn_and_cancel() -> TaskId {
    let task = spawn_task(|| (), |()| {});
    let id = task.id();
    task.cancel();
    id
}

#[test]
fn a_stream_drained_again_from_inside_its_item_keeps_the_rest_in_order_and_its_end() {
    hold_work();
    let seen: Rc<RefCell<Vec<u32>>> = Rc::default();
    let sink = Rc::clone(&seen);
    let more = Cell::new(true);
    let (send, receive) = std::sync::mpsc::channel::<Emitter<u32>>();
    let stream = spawn_stream(
        move |out| {
            out.emit(1);
            send.send(out).ok();
        },
        move |n| {
            sink.borrow_mut().push(n);
            if more.replace(false) {
                let out = receive.recv().expect("the work handed its end over");
                out.emit(2);
                out.emit(3);
                drop(out);
                drain_tasks();
            }
        },
        || {},
    );
    run_work();
    assert_eq!(*seen.borrow(), [1]);
    drain_tasks();
    assert_eq!(*seen.borrow(), [1, 2, 3]);
    assert!(!stream.is_pending());
}

#[test]
fn whoever_observes_may_end_and_start_tasks_and_stops_with_its_registration() {
    hold_work();
    let told = Rc::new(Cell::new(0));
    let counted = Rc::clone(&told);
    let registration = observe_tasks(move |event| {
        counted.set(counted.get() + 1);
        match event {
            TaskEvent::Started(task) if task.kind == TaskKind::Task => {
                cancel_task(task.id);
                spawn_stream(|_: Emitter<()>| {}, |()| {}, || {});
            }
            _ => {}
        }
    });
    let task = spawn_task(|| (), |()| {});
    assert!(!task.is_pending());
    assert_eq!(running_tasks().len(), 1, "the one started in its place");
    assert_eq!(told.get(), 3);

    drop(registration);
    run_work();
    assert_eq!(told.get(), 3);
}
