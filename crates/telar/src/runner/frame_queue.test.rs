use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use super::*;
use geometry_core::Rect;

fn frame(generation: u64, owed: bool) -> FrameMsg {
    FrameMsg {
        width: 100,
        height: 50,
        scale_factor: 1.0,
        generation,
        commands: vec![DrawCommand::PushClip {
            rect: Rect::new(generation as f32, 0.0, 1.0, 1.0),
            radius: Default::default(),
        }],
        clear: None,
        owed,
    }
}

fn next_frame(end: &RenderEnd) -> Option<FrameMsg> {
    match end.next(Some(web_time::Instant::now())) {
        Work::Frame(frame) => Some(frame),
        _ => None,
    }
}

#[test]
fn only_the_newest_frame_waits_and_the_buffers_of_the_others_come_back() {
    let (thread, end) = frame_queue(None);
    for generation in 1..=3 {
        assert!(thread.submit(frame(generation, false)));
    }

    assert_eq!(next_frame(&end).map(|f| f.generation), Some(3));
    assert!(next_frame(&end).is_none(), "nothing older is left to draw");
    let spent = std::iter::from_fn(|| thread.take_spent()).count();
    assert_eq!(spent, 2, "one buffer for each frame replaced");
}

#[test]
fn a_frame_owes_what_the_one_it_replaced_did() {
    let (thread, end) = frame_queue(None);
    thread.submit(frame(1, true));
    thread.submit(frame(2, false));
    assert!(next_frame(&end).is_some_and(|f| f.generation == 2 && f.owed));

    thread.submit(frame(3, false));
    assert!(
        next_frame(&end).is_some_and(|f| !f.owed),
        "once handed over, nothing is owed twice"
    );
}

#[test]
fn the_frame_left_last_is_handed_over_before_the_queue_closes() {
    let (thread, end) = frame_queue(None);
    thread.submit(frame(1, false));
    drop(thread);
    assert!(next_frame(&end).is_some());
    assert!(matches!(end.next(None), Work::Closed));
}

#[test]
fn a_thread_that_dies_is_lost_wakes_the_loop_and_keeps_nobody_waiting() {
    let woken = Arc::new(AtomicU32::new(0));
    let wakes = Arc::clone(&woken);
    let (thread, end) = frame_queue(Some(Arc::new(move || {
        wakes.fetch_add(1, Ordering::SeqCst);
    })));
    thread.submit(frame(1, false));
    let dying = std::thread::spawn(move || {
        while !matches!(end.next(None), Work::Forget(_)) {}
        panic!("the renderer cannot forget");
    });

    thread.forget_frames();
    assert!(dying.join().is_err());
    assert!(thread.is_lost());
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    assert!(
        !thread.submit(frame(2, false)),
        "a frame left for nobody is not taken"
    );
    thread.forget_frames();
}

#[test]
fn a_thread_let_go_ends_without_waking_the_loop() {
    let woken = Arc::new(AtomicU32::new(0));
    let wakes = Arc::clone(&woken);
    let (thread, end) = frame_queue(Some(Arc::new(move || {
        wakes.fetch_add(1, Ordering::SeqCst);
    })));
    drop(thread);
    drop(end);
    assert_eq!(woken.load(Ordering::SeqCst), 0);
}

#[test]
fn waiting_for_work_ends_at_the_moment_asked_for() {
    let (_thread, end) = frame_queue(None);
    let until = web_time::Instant::now() + Duration::from_millis(5);
    assert!(matches!(end.next(Some(until)), Work::TimeUp));
    assert!(web_time::Instant::now() >= until);
}
