use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use super::*;
use crate::task::tests::serial;

fn flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn no_worker_left() -> bool {
    lock().workers.is_empty()
}

/// Submits a job that sleeps for `millis` once a worker has taken it, then sets the returned flag, and comes back once it is running.
fn run_sleeping(millis: u64) -> Arc<AtomicBool> {
    let finished = flag();
    let done = Arc::clone(&finished);
    let (running, taken) = mpsc::channel();
    submit(Box::new(move || {
        let _ = running.send(());
        std::thread::sleep(Duration::from_millis(millis));
        done.store(true, Ordering::Relaxed);
    }));
    taken.recv().expect("a worker takes the job");
    finished
}

#[test]
fn joining_waits_for_the_running_job_and_leaves_no_worker() {
    let _serial = serial();
    let finished = run_sleeping(50);
    shutdown_and_join();
    assert!(finished.load(Ordering::Relaxed), "the job finished first");
    assert!(no_worker_left());
}

#[test]
fn a_job_submitted_while_the_pool_is_joined_is_joined_too() {
    let _serial = serial();
    let started = flag();
    let finished = flag();
    let (start, done) = (Arc::clone(&started), Arc::clone(&finished));
    let (running, taken) = mpsc::channel();
    submit(Box::new(move || {
        let _ = running.send(());
        std::thread::sleep(Duration::from_millis(50));
        submit(Box::new(move || {
            start.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(50));
            done.store(true, Ordering::Relaxed);
        }));
    }));
    taken.recv().expect("a worker takes the job");
    shutdown_and_join();
    assert!(no_worker_left(), "the worker grown for it is joined");
    assert!(
        !started.load(Ordering::Relaxed) || finished.load(Ordering::Relaxed),
        "it was dropped unrun, or ran to its end"
    );
}

/// The idle worker counts as idle until it wakes, so the second job must not count on it too: it would wait behind one that blocks.
#[test]
fn jobs_submitted_at_once_do_not_wait_for_each_other_on_the_one_idle_worker() {
    let _serial = serial();
    run_sleeping(0);
    while idle_and_spawned().0 == 0 {
        std::thread::yield_now();
    }
    let (release, released) = mpsc::channel::<()>();
    let (ran, second) = mpsc::channel();
    submit(Box::new(move || {
        let _ = released.recv();
    }));
    submit(Box::new(move || {
        let _ = ran.send(());
    }));
    let second_ran = second.recv_timeout(Duration::from_secs(5)).is_ok();
    drop(release);
    shutdown_and_join();
    assert!(second_ran, "the second job runs while the first blocks");
}

/// More jobs than there may be workers, so the last ones wait for a worker that a job already panicked on.
#[test]
fn jobs_in_line_behind_ones_that_panic_still_run() {
    let _serial = serial();
    let started = Arc::new(std::sync::Barrier::new(MAX_WORKERS + 1));
    for _ in 0..MAX_WORKERS {
        let started = Arc::clone(&started);
        submit(Box::new(move || {
            started.wait();
            std::panic::resume_unwind(Box::new("a job that panics"));
        }));
    }
    let (ran, last) = mpsc::channel();
    submit(Box::new(move || {
        let _ = ran.send(());
    }));
    started.wait();
    let last_ran = last.recv_timeout(Duration::from_secs(5)).is_ok();
    shutdown_and_join();
    assert!(last_ran, "a worker outlives the panic of its job");
}

/// A guest that panicked is quiesced all the same, so the join must not trip on a lock its panic poisoned.
#[test]
fn joining_survives_a_poisoned_pool_lock() {
    let _serial = serial();
    let poisoner = std::thread::spawn(|| {
        let _state = lock();
        panic!("a panic while the pool is locked");
    });
    assert!(poisoner.join().is_err());
    assert!(
        POOL.state.is_poisoned(),
        "precondition: the lock is poisoned"
    );
    let finished = run_sleeping(20);
    shutdown_and_join();
    assert!(finished.load(Ordering::Relaxed));
    assert!(no_worker_left());
}
