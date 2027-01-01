use std::cell::RefCell;
use std::num::NonZeroU64;
use std::panic::catch_unwind;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use web_time::Instant;

use super::*;
use crate::runtime::{set_current_surface, set_surface_enter_hook};

// `TASK_WAKER` and the pool are process-global while the registries are per-thread, so every test here serializes on this.
static SERIAL: Mutex<()> = Mutex::new(());

pub(in crate::task) fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn drain_until(done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "task never completed");
        std::thread::sleep(Duration::from_millis(1));
        drain_tasks();
    }
}

#[test]
fn result_crosses_back_to_the_spawning_thread() {
    let _serial = serial();
    let got = Rc::new(std::cell::Cell::new(0i32));
    let sink = Rc::clone(&got);
    spawn_task(|| 6 * 7, move |v| sink.set(v));
    drain_until(|| got.get() != 0);
    assert_eq!(got.get(), 42);
    assert_eq!(running_tasks().len(), 0);
}

#[test]
fn cancel_discards_the_result() {
    let _serial = serial();
    let ran = Rc::new(std::cell::Cell::new(false));
    let sink = Rc::clone(&ran);
    let task = spawn_task(|| 1u8, move |_| sink.set(true));
    task.cancel();
    assert_eq!(running_tasks().len(), 0);
    std::thread::sleep(Duration::from_millis(20));
    drain_tasks();
    assert!(!ran.get(), "a canceled task must not run its callback");
}

#[test]
fn a_signal_holds_a_task_for_one_handler_to_start_and_another_to_cancel() {
    let _serial = serial();
    let ran = Rc::new(std::cell::Cell::new(0));
    let sink = Rc::clone(&ran);
    let current = crate::signal(None::<Task>);
    let start = move || {
        let sink = Rc::clone(&sink);
        current.set(Some(spawn_task(|| 1, move |n| sink.set(sink.get() + n))));
    };
    let cancel = move || {
        current.peek().is_some_and(|task| {
            let pending = task.is_pending();
            task.cancel();
            pending && !task.is_pending()
        })
    };

    start();
    assert!(cancel());
    assert!(!cancel(), "canceling one that has ended does nothing");
    start();
    drain_until(|| running_tasks().is_empty());
    assert_eq!(ran.get(), 1);
}

#[test]
fn a_panicking_worker_abandons_its_callback() {
    let _serial = serial();
    let ran = Rc::new(std::cell::Cell::new(false));
    let sink = Rc::clone(&ran);
    spawn_task(
        || -> u8 { panic!("worker blew up") },
        move |_| sink.set(true),
    );
    drain_until(|| running_tasks().is_empty());
    assert!(
        !ran.get(),
        "a worker that panicked has no result to deliver"
    );
}

// Mirrors the effect flush: a callback resolves against the surface world that spawned it, whichever surface's frame happens to drain the queue.
#[test]
fn completion_reenters_the_spawning_surface() {
    let _serial = serial();
    set_surface_enter_hook(|handle, run| {
        let prev = set_current_surface(handle);
        run();
        set_current_surface(prev);
    });

    let seen = Rc::new(std::cell::Cell::new(None::<SurfaceHandle>));
    let sink = Rc::clone(&seen);
    crate::enter_surface(Some(handle(7)), || {
        spawn_task(|| (), move |()| sink.set(current_surface()))
    });

    crate::enter_surface(Some(handle(9)), || drain_until(|| !seen.get().is_none()));
    assert_eq!(seen.get(), Some(handle(7)));
}

#[test]
fn a_finishing_worker_wakes_the_loop() {
    let _serial = serial();
    static WAKES: AtomicUsize = AtomicUsize::new(0);
    WAKES.store(0, Ordering::SeqCst);
    set_task_waker(|| {
        WAKES.fetch_add(1, Ordering::SeqCst);
    });

    spawn_task(|| (), |()| {});
    drain_until(|| running_tasks().is_empty());
    assert!(
        WAKES.load(Ordering::SeqCst) >= 1,
        "a finished worker has to wake the loop, or its result waits for an unrelated frame"
    );
}

#[test]
fn a_stream_delivers_every_item_in_order_then_closes() {
    let _serial = serial();
    let seen: Rc<RefCell<Vec<u32>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let closed = Rc::new(std::cell::Cell::new(false));
    let closed_sink = Rc::clone(&closed);
    spawn_stream(
        |out| {
            for i in 0..8u32 {
                out.emit(i);
            }
        },
        move |i| sink.borrow_mut().push(i),
        move || closed_sink.set(true),
    );
    drain_until(|| running_tasks().is_empty());
    assert_eq!(*seen.borrow(), (0..8).collect::<Vec<u32>>());
    assert!(closed.get(), "on_end must run once the worker returns");
}

#[test]
fn canceling_a_stream_stops_its_worker() {
    let _serial = serial();
    let seen = Rc::new(std::cell::Cell::new(0u32));
    let sink = Rc::clone(&seen);
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    static EMITTED: AtomicUsize = AtomicUsize::new(0);
    EMITTED.store(0, Ordering::SeqCst);

    let task = spawn_stream(
        move |out| {
            started_tx.send(()).ok();
            while !out.is_canceled() {
                out.emit(1u32);
                EMITTED.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1));
            }
        },
        move |i| sink.set(sink.get() + i),
        || unreachable!("on_end must not run for a canceled stream"),
    );

    started_rx.recv().expect("worker never started");
    task.cancel();
    assert_eq!(
        running_tasks().len(),
        0,
        "cancel releases the callback at once"
    );

    std::thread::sleep(Duration::from_millis(60));
    let settled = EMITTED.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(
        settled,
        EMITTED.load(Ordering::SeqCst),
        "cancel must stop the stream worker, not just mute it"
    );
    drain_tasks();
    assert_eq!(seen.get(), 0, "no item may be delivered after cancel");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_pool_reuses_an_idle_thread() {
    let _serial = serial();
    spawn_task(|| (), |()| {});
    drain_until(|| running_tasks().is_empty());
    drain_until(|| super::pool::idle_and_spawned().0 > 0);
    let (_, spawned_before) = super::pool::idle_and_spawned();

    spawn_task(|| (), |()| {});
    drain_until(|| running_tasks().is_empty());
    assert!(
        super::pool::idle_and_spawned().1 <= spawned_before,
        "a task submitted while a worker is idle should run on it rather than on a new thread"
    );
}

struct DropFlag(Rc<std::cell::Cell<bool>>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

/// A task's callback is code of the build that spawned it, so releasing the thread before that build is unloaded drops it, and a value its worker posts afterwards has nothing to run.
#[test]
fn releasing_a_thread_drops_the_callbacks_of_its_pending_tasks() {
    let _serial = serial();
    std::thread::spawn(|| {
        let dropped = Rc::new(std::cell::Cell::new(false));
        let flag = DropFlag(dropped.clone());
        let task = spawn_task(
            || std::thread::sleep(Duration::from_millis(20)),
            move |()| drop(flag),
        );
        assert!(task.is_pending());
        crate::thread_exit::release_thread();
        assert!(dropped.get());
        assert!(!task.is_pending());
        std::thread::sleep(Duration::from_millis(40));
        drain_tasks();
    })
    .join()
    .unwrap();
}

/// A surface's tasks are canceled with it, but one that is torn down some other way still has no world to run them in, and the active one is another surface's.
#[test]
fn a_disposed_surfaces_task_never_runs() {
    let _serial = serial();
    let ran = Rc::new(std::cell::Cell::new(false));
    let sink = Rc::clone(&ran);
    let previous = set_current_surface(Some(handle(11)));
    let task = spawn_task(|| (), move |()| sink.set(true));
    set_current_surface(previous);

    crate::dispose_surface(handle(11));
    drain_until(|| !task.is_pending());
    assert!(!ran.get(), "its callback was dropped, not run");
}

/// A stream's entry is out of the registry while its item runs, so a surface torn down from inside that item cannot be canceled there, and putting the entry back would keep delivering into a world that is gone.
#[test]
fn a_stream_whose_surface_goes_away_inside_its_item_is_stopped() {
    let _serial = serial();
    let surface = handle(12);
    let seen = Rc::new(std::cell::Cell::new(0u32));
    let sink = Rc::clone(&seen);
    let (resume_tx, resume_rx) = std::sync::mpsc::channel();
    let (stopped_tx, stopped_rx) = std::sync::mpsc::channel();

    let previous = set_current_surface(Some(surface));
    let task = spawn_stream(
        move |out| {
            out.emit(1u32);
            resume_rx.recv().ok();
            stopped_tx.send(out.is_canceled()).ok();
            out.emit(2u32);
        },
        move |i| {
            sink.set(sink.get() + i);
            crate::dispose_surface(surface);
        },
        || unreachable!("on_end must not run for a stream whose surface is gone"),
    );
    set_current_surface(previous);

    drain_until(|| seen.get() != 0);
    assert!(
        !task.is_pending(),
        "the stream is released with its surface"
    );
    resume_tx.send(()).ok();
    assert_eq!(
        stopped_rx.recv_timeout(Duration::from_secs(5)),
        Ok(true),
        "its worker is told to stop"
    );
    std::thread::sleep(Duration::from_millis(20));
    drain_tasks();
    assert_eq!(
        seen.get(),
        1,
        "nothing is delivered after its surface went away"
    );
}

fn handle(id: u64) -> SurfaceHandle {
    SurfaceHandle::from_raw(NonZeroU64::new(id).expect("a surface id counts from one"))
}

/// A held surface's work waits on this thread until it is run, then comes back, in the order it was started, at the next drain; another surface's work is not held.
#[test]
fn a_held_surface_s_work_runs_where_it_is_run_and_in_order() {
    let _serial = serial();
    let order = Rc::new(RefCell::new(Vec::new()));
    hold_tasks(handle(15));
    let previous = set_current_surface(Some(handle(15)));
    for n in [1, 2] {
        let sink = Rc::clone(&order);
        spawn_task(move || n * 10, move |v| sink.borrow_mut().push(v));
    }
    set_current_surface(previous);
    let elsewhere = Rc::new(std::cell::Cell::new(0));
    let sink = Rc::clone(&elsewhere);
    crate::enter_surface(Some(handle(16)), || {
        spawn_task(|| 7, move |v| sink.set(v));
    });

    drain_until(|| elsewhere.get() == 7);
    assert!(order.borrow().is_empty(), "the held work has not run");
    assert!(run_held_tasks(handle(15)));
    crate::enter_surface(Some(handle(15)), drain_tasks);
    assert_eq!(*order.borrow(), [10, 20]);
    assert!(!run_held_tasks(handle(15)), "nothing is left");
    release_tasks(handle(15));
}

#[test]
fn held_work_that_panics_leaves_the_rest_of_the_surface_s_to_run_and_then_says_so() {
    let _serial = serial();
    let surface = handle(18);
    hold_tasks(surface);
    let got = Rc::new(std::cell::Cell::new(0));
    let sink = Rc::clone(&got);
    let previous = set_current_surface(Some(surface));
    spawn_task(|| panic!("the first one failed"), |()| {});
    spawn_task(|| 5, move |v| sink.set(v));
    set_current_surface(previous);

    let raised = catch_unwind(|| run_held_tasks(surface)).unwrap_err();
    drain_tasks();

    assert_eq!(raised.downcast_ref::<&str>(), Some(&"the first one failed"));
    assert_eq!(got.get(), 5);
    release_tasks(surface);
}

/// Releasing a held surface sends the work it still keeps to the workers.
#[test]
fn releasing_a_held_surface_hands_its_work_to_the_workers() {
    let _serial = serial();
    hold_tasks(handle(17));
    let got = Rc::new(std::cell::Cell::new(0));
    let sink = Rc::clone(&got);
    crate::enter_surface(Some(handle(17)), || {
        spawn_task(|| 5, move |v| sink.set(v));
    });
    release_tasks(handle(17));
    crate::enter_surface(Some(handle(17)), || drain_until(|| got.get() == 5));
    assert!(!run_held_tasks(handle(17)));
}

#[test]
fn a_drain_from_inside_a_callback_overtakes_nothing_already_on_its_way() {
    let _serial = serial();
    let surface = handle(19);
    hold_tasks(surface);
    let previous = set_current_surface(Some(surface));
    let kept = std::sync::Arc::new(Mutex::new(None));
    let end = std::sync::Arc::clone(&kept);
    spawn_task(
        || (),
        move |()| {
            let emitter: Option<Emitter<u32>> = end.lock().unwrap().take();
            drop(emitter);
            drain_tasks();
        },
    );
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (items, ended) = (Rc::clone(&heard), Rc::clone(&heard));
    spawn_stream(
        move |out| {
            out.emit(1);
            *kept.lock().unwrap() = Some(out);
        },
        move |item| items.borrow_mut().push(Some(item)),
        move || ended.borrow_mut().push(None),
    );
    set_current_surface(previous);

    run_held_tasks(surface);
    drain_tasks();

    assert_eq!(*heard.borrow(), [Some(1), None]);
    release_tasks(surface);
}

#[cfg(target_arch = "wasm32")]
mod in_a_browser {
    use wasm_bindgen_futures::js_sys::Promise;
    use wasm_bindgen_futures::wasm_bindgen::JsValue;
    use wasm_bindgen_futures::{JsFuture, js_sys, spawn_local};
    use wasm_bindgen_test::wasm_bindgen_test;

    use super::*;

    async fn resolved() {
        let now = Promise::resolve(&JsValue::NULL);
        JsFuture::from(now).await.expect("it resolves");
    }

    /// Lets the browser run everything it has under way, as it does between two frames.
    async fn between_frames() {
        let later = js_sys::eval("new Promise(done => setTimeout(done))").expect("it parses");
        JsFuture::from(Promise::from(later))
            .await
            .expect("it resolves");
    }

    #[wasm_bindgen_test]
    async fn pieces_a_task_of_the_browser_reads_between_two_frames_are_told_in_the_next() {
        let told = Rc::new(RefCell::new(Vec::new()));
        let (pieces, ended) = (Rc::clone(&told), Rc::clone(&told));
        spawn_stream(
            |out| {
                spawn_local(async move {
                    for piece in 0..1_000 {
                        resolved().await;
                        out.emit(piece);
                    }
                });
            },
            move |piece| pieces.borrow_mut().push(Some(piece)),
            move || ended.borrow_mut().push(None),
        );
        between_frames().await;
        drain_tasks();
        let told = told.take();
        assert!(told.into_iter().eq((0..1_000).map(Some).chain([None])));
    }

    #[wasm_bindgen_test]
    async fn a_task_of_the_browser_learns_that_nobody_listens_and_is_told_to_nobody() {
        let told = Rc::new(std::cell::Cell::new(0));
        let sink = Rc::clone(&told);
        let stopped = std::sync::Arc::new(AtomicUsize::new(0));
        let noted = std::sync::Arc::clone(&stopped);
        let task = spawn_stream(
            move |out| {
                spawn_local(async move {
                    while !out.is_canceled() {
                        out.emit(());
                        between_frames().await;
                    }
                    noted.fetch_add(1, Ordering::Relaxed);
                });
            },
            move |()| sink.set(sink.get() + 1),
            || unreachable!("a stream given up says no end"),
        );
        between_frames().await;
        drain_tasks();
        let before = told.get();
        assert!(before > 0);
        task.cancel();
        between_frames().await;
        between_frames().await;
        drain_tasks();
        assert_eq!((told.get(), stopped.load(Ordering::Relaxed)), (before, 1));
    }
}
