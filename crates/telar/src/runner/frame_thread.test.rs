use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use web_time::Instant;

use geometry_core::Rect;
use renderer_core::{DrawCommand, RectStyle, RendererError};

use super::*;

/// Stands in for a real backend so the pipeline itself can be tested: what it was asked to draw, at what size, and how many frames actually reached it.
struct StubBackend {
    scales_itself: bool,
    rendered: Arc<AtomicU32>,
    report: std::sync::mpsc::Sender<Drawn>,
    size: (u32, u32),
    bound: bool,
    bound_before_first_frame: Arc<AtomicBool>,
    idle_sweep_after: Option<Duration>,
    sweeps: Arc<AtomicU32>,
    idle_release_after: Option<Duration>,
    // How many sweeps had run when each release did.
    releases: Arc<std::sync::Mutex<Vec<u32>>>,
    // What each release asks for in turn, as a buffer still held would.
    retries: Vec<Duration>,
    drawn_at_each_forget: Arc<std::sync::Mutex<Vec<u32>>>,
}

fn eventually(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl RenderBackend for StubBackend {
    fn applies_scale_factor(&self) -> bool {
        self.scales_itself
    }

    fn bind_to_render_thread(&mut self) {
        self.bound = true;
    }

    fn idle_sweep_after(&self) -> Option<Duration> {
        self.idle_sweep_after
    }

    fn sweep_idle_caches(&mut self) {
        self.sweeps.fetch_add(1, Ordering::SeqCst);
    }

    fn idle_release_after(&self) -> Option<Duration> {
        self.idle_release_after
    }

    fn release_idle_buffers(&mut self) -> Option<Duration> {
        let sweeps = self.sweeps.load(Ordering::SeqCst);
        self.releases.lock().unwrap().push(sweeps);
        self.retries.pop()
    }

    fn forget_frames(&mut self) {
        let drawn = self.rendered.load(Ordering::SeqCst);
        self.drawn_at_each_forget.lock().unwrap().push(drawn);
    }

    fn begin_frame(
        &mut self,
        width: u32,
        height: u32,
        _scale_factor: f32,
        _generation: u64,
    ) -> Result<(), RendererError> {
        if self.rendered.load(Ordering::SeqCst) == 0 {
            self.bound_before_first_frame
                .store(self.bound, Ordering::SeqCst);
        }
        self.size = (width, height);
        Ok(())
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        _clear: Option<renderer_core::Color>,
    ) -> Result<(), RendererError> {
        self.rendered.fetch_add(1, Ordering::SeqCst);
        let _ = self
            .report
            .send((self.size.0, self.size.1, commands.to_vec()));
        Ok(())
    }
}

fn rect(x: f32) -> DrawCommand {
    DrawCommand::Rect {
        rect: Rect::new(x, 0.0, 10.0, 10.0),
        style: Arc::new(RectStyle::default()),
    }
}

fn frame(width: u32, height: u32, scale_factor: f32) -> FrameMsg {
    FrameMsg {
        width,
        height,
        scale_factor,
        generation: 0,
        commands: vec![rect(20.0)],
        clear: None,
        owed: false,
    }
}

/// What one call to `render_frame` was handed: the surface size in force, and the commands themselves.
type Drawn = (u32, u32, Vec<DrawCommand>);

fn stub(
    scales_itself: bool,
) -> (
    StubBackend,
    Arc<AtomicU32>,
    std::sync::mpsc::Receiver<Drawn>,
) {
    let (backend, rendered, seen, _) = stub_watching_bind(scales_itself);
    (backend, rendered, seen)
}

fn stub_watching_bind(
    scales_itself: bool,
) -> (
    StubBackend,
    Arc<AtomicU32>,
    std::sync::mpsc::Receiver<Drawn>,
    Arc<AtomicBool>,
) {
    let rendered = Arc::new(AtomicU32::new(0));
    let bound_before_first_frame = Arc::new(AtomicBool::new(false));
    let (report, seen) = std::sync::mpsc::channel();
    (
        StubBackend {
            scales_itself,
            rendered: Arc::clone(&rendered),
            report,
            size: (0, 0),
            bound: false,
            bound_before_first_frame: Arc::clone(&bound_before_first_frame),
            idle_sweep_after: None,
            sweeps: Arc::new(AtomicU32::new(0)),
            idle_release_after: None,
            releases: Arc::default(),
            retries: Vec::new(),
            drawn_at_each_forget: Arc::default(),
        },
        rendered,
        seen,
        bound_before_first_frame,
    )
}

fn x_of(command: &DrawCommand) -> f32 {
    match command {
        DrawCommand::Rect { rect, .. } => rect.x,
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn a_backend_that_does_not_scale_is_handed_scaled_commands() {
    let (backend, _rendered, seen) = stub(false);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 2.0));
    let (_, _, commands) = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        x_of(&commands[0]),
        40.0,
        "20px at scale 2 is 40 physical px"
    );

    drop(thread);
    join.join().unwrap();
}

// Hardware folds the scale into its shader transform, so pre-scaling would apply it twice.
#[test]
fn a_backend_that_scales_itself_is_handed_logical_commands() {
    let (backend, _rendered, seen) = stub(true);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 2.0));
    let (_, _, commands) = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        x_of(&commands[0]),
        20.0,
        "left in logical px for the shader"
    );

    drop(thread);
    join.join().unwrap();
}

// Regression: the software rasterizer reached its first string with a shaper that had been handed no fonts, which on Android aborts the process outright.
#[test]
fn the_backend_is_bound_to_the_thread_before_the_first_frame() {
    let (backend, _rendered, seen, bound_first) = stub_watching_bind(false);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 1.0));
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        bound_first.load(Ordering::SeqCst),
        "bind_to_render_thread must run before the first begin_frame"
    );

    drop(thread);
    join.join().unwrap();
}

#[test]
fn an_idle_render_thread_sweeps_its_own_caches_once() {
    let (mut backend, _rendered, seen, _) = stub_watching_bind(false);
    backend.idle_sweep_after = Some(Duration::from_millis(200));
    let sweeps = Arc::clone(&backend.sweeps);
    let (thread, join) = spawn_render_thread(backend, None);

    let arriving_until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < arriving_until {
        thread.submit(frame(100, 50, 1.0));
        seen.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(sweeps.load(Ordering::SeqCst), 0, "not while frames arrive");

    eventually("the idle sweep", || sweeps.load(Ordering::SeqCst) == 1);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(
        sweeps.load(Ordering::SeqCst),
        1,
        "one sweep per idle stretch, not a repeating timer"
    );

    drop(thread);
    join.join().unwrap();
}

#[test]
fn joining_hands_the_renderer_back() {
    let (backend, _rendered, seen) = stub(false);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(320, 240, 1.0));
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(thread);

    let recovered = join.join().expect("render thread panicked");
    assert_eq!(recovered.size, (320, 240), "state survived the join");
}

#[test]
fn an_idle_render_thread_releases_its_buffers_before_it_sweeps_and_each_once() {
    let (mut backend, _rendered, seen, _) = stub_watching_bind(false);
    backend.idle_release_after = Some(Duration::from_millis(20));
    backend.idle_sweep_after = Some(Duration::from_millis(120));
    let sweeps = Arc::clone(&backend.sweeps);
    let releases = Arc::clone(&backend.releases);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 1.0));
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
    eventually("the idle sweep", || sweeps.load(Ordering::SeqCst) == 1);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        *releases.lock().unwrap(),
        [0],
        "one release per idle stretch, ahead of the sweep"
    );
    assert_eq!(sweeps.load(Ordering::SeqCst), 1);

    thread.submit(frame(100, 50, 1.0));
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
    eventually("the second idle release", || {
        releases.lock().unwrap().len() == 2
    });
    assert_eq!(
        *releases.lock().unwrap(),
        [0, 1],
        "a frame starts a new idle stretch"
    );

    drop(thread);
    join.join().unwrap();
}

#[test]
fn a_render_thread_that_ends_gives_back_a_renderer_with_its_buffers_released() {
    let (backend, _rendered, seen, _) = stub_watching_bind(false);
    let releases = Arc::clone(&backend.releases);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 1.0));
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(thread);
    join.join().unwrap();
    assert_eq!(releases.lock().unwrap().len(), 1);
}

#[test]
fn an_idle_release_that_asks_to_be_retried_runs_again_until_it_is_done() {
    let (mut backend, _rendered, seen, _) = stub_watching_bind(false);
    backend.idle_release_after = Some(Duration::from_millis(20));
    backend.idle_sweep_after = Some(Duration::from_millis(400));
    backend.retries = vec![Duration::from_millis(30), Duration::from_millis(10)];
    let sweeps = Arc::clone(&backend.sweeps);
    let releases = Arc::clone(&backend.releases);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 1.0));
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
    eventually("the second retry", || releases.lock().unwrap().len() == 3);
    assert_eq!(
        *releases.lock().unwrap(),
        [0, 0, 0],
        "retried twice before the sweep, which keeps its own time"
    );
    eventually("the idle sweep", || sweeps.load(Ordering::SeqCst) == 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        releases.lock().unwrap().len(),
        3,
        "not retried again once a release asks for nothing"
    );

    drop(thread);
    join.join().unwrap();
}

#[test]
fn a_forget_is_handled_after_the_frames_sent_before_it_and_answered_once_done() {
    let (backend, _rendered, seen) = stub(true);
    let drawn_at_each_forget = Arc::clone(&backend.drawn_at_each_forget);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame(100, 50, 1.0));
    thread.forget_frames();
    assert_eq!(
        *drawn_at_each_forget.lock().unwrap(),
        [1],
        "the frame sent first is drawn before the backend forgets"
    );
    seen.recv_timeout(Duration::from_secs(5)).unwrap();

    drop(thread);
    join.join().unwrap();
}

#[derive(Clone, Copy)]
enum Fault {
    BeginErr,
    RenderErr,
    RenderPanic,
    Unfinished,
}

/// Goes through its faults one frame at a time, then draws; what it drew is reported.
struct FaultyBackend {
    // The frame no attempt ever shows, by where its rectangle is.
    never_shown: Option<f32>,
    faults: std::vec::IntoIter<Fault>,
    fault: Option<Fault>,
    drawn: std::sync::mpsc::Sender<f32>,
    forgets: Arc<AtomicU32>,
    releases: Arc<AtomicU32>,
}

impl RenderBackend for FaultyBackend {
    fn begin_frame(
        &mut self,
        _width: u32,
        _height: u32,
        _scale_factor: f32,
        _generation: u64,
    ) -> Result<(), RendererError> {
        self.fault = self.faults.next();
        match self.fault {
            Some(Fault::BeginErr) => Err(RendererError::Resize("no".into())),
            _ => Ok(()),
        }
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        _clear: Option<renderer_core::Color>,
    ) -> Result<(), RendererError> {
        match self.fault {
            Some(Fault::RenderErr) => Err(RendererError::SurfaceUnavailable("no".into())),
            Some(Fault::RenderPanic) => panic!("device lost"),
            _ if self.never_shown == Some(x_of(&commands[0])) => {
                Err(RendererError::SurfaceUnavailable("no".into()))
            }
            _ => {
                let _ = self.drawn.send(x_of(&commands[0]));
                Ok(())
            }
        }
    }

    fn is_unfinished(&self) -> bool {
        matches!(self.fault, Some(Fault::Unfinished))
    }

    fn forget_frames(&mut self) {
        self.forgets.fetch_add(1, Ordering::SeqCst);
    }

    fn idle_release_after(&self) -> Option<Duration> {
        Some(Duration::from_millis(50))
    }

    fn release_idle_buffers(&mut self) -> Option<Duration> {
        self.releases.fetch_add(1, Ordering::SeqCst);
        None
    }
}

fn faulty(faults: Vec<Fault>) -> (FaultyBackend, std::sync::mpsc::Receiver<f32>) {
    let (drawn, seen) = std::sync::mpsc::channel();
    (
        FaultyBackend {
            never_shown: None,
            faults: faults.into_iter(),
            fault: None,
            drawn,
            forgets: Arc::default(),
            releases: Arc::default(),
        },
        seen,
    )
}

fn frame_at(x: f32) -> FrameMsg {
    FrameMsg {
        commands: vec![rect(x)],
        ..frame(100, 50, 1.0)
    }
}

const PATIENCE: Duration = Duration::from_secs(10);

#[test]
fn a_frame_the_renderer_fails_on_or_panics_in_is_drawn_again_until_it_is_shown() {
    let (backend, seen) = faulty(vec![Fault::BeginErr, Fault::RenderErr, Fault::RenderPanic]);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame_at(7.0));
    assert_eq!(seen.recv_timeout(PATIENCE), Ok(7.0));
    eventually("the buffer's return", || thread.take_spent().is_some());

    drop(thread);
    join.join().expect("the thread survived every fault");
    assert!(seen.recv().is_err(), "once shown, it is not drawn again");
}

#[test]
fn a_frame_shown_unfinished_is_drawn_again_until_it_is_whole() {
    let (backend, seen) = faulty(vec![Fault::Unfinished, Fault::Unfinished]);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame_at(7.0));
    for _ in 0..3 {
        assert_eq!(seen.recv_timeout(PATIENCE), Ok(7.0));
    }
    eventually("the buffer's return", || thread.take_spent().is_some());

    drop(thread);
    join.join().unwrap();
    assert!(seen.recv().is_err(), "once whole, it is not drawn again");
}

#[test]
fn a_newer_frame_is_drawn_in_place_of_one_that_could_not_be_shown() {
    let (mut backend, seen) = faulty(Vec::new());
    backend.never_shown = Some(1.0);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame_at(1.0));
    thread.submit(frame_at(2.0));
    assert_eq!(seen.recv_timeout(PATIENCE), Ok(2.0));

    drop(thread);
    join.join().unwrap();
    assert!(seen.recv().is_err());
}

#[test]
fn a_forget_lets_go_of_a_frame_waiting_to_be_drawn_again() {
    let (mut backend, seen) = faulty(Vec::new());
    backend.never_shown = Some(0.0);
    let forgets = Arc::clone(&backend.forgets);
    let (thread, join) = spawn_render_thread(backend, None);
    let style = Arc::new(RectStyle::default());
    thread.submit(FrameMsg {
        commands: vec![DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            style: Arc::clone(&style),
        }],
        ..frame(100, 50, 1.0)
    });

    thread.forget_frames();
    assert_eq!(forgets.load(Ordering::SeqCst), 1);
    assert_eq!(
        Arc::strong_count(&style),
        1,
        "nothing the frame carried is held once the forget is answered"
    );

    drop(thread);
    join.join().unwrap();
    assert!(seen.recv().is_err());
}

#[test]
fn a_renderer_that_shows_nothing_still_gives_its_idle_buffers_back() {
    let (mut backend, _seen) = faulty(Vec::new());
    backend.never_shown = Some(1.0);
    let releases = Arc::clone(&backend.releases);
    let (thread, join) = spawn_render_thread(backend, None);

    thread.submit(frame_at(1.0));
    eventually("the idle release", || releases.load(Ordering::SeqCst) == 1);

    drop(thread);
    join.join().unwrap();
}

#[test]
fn a_frame_is_tried_again_soon_then_ever_less_often_until_it_is_shown() {
    let started = Instant::now();
    let mut retry = Retry::default();
    let unavailable = || Ok(Err(RendererError::SurfaceUnavailable("no".into())));
    let waits: Vec<Duration> = (0..12)
        .map(|_| {
            assert!(!retry.settle(unavailable(), started));
            retry.at().expect("it is due again") - started
        })
        .collect();

    assert_eq!(waits[0], FRAME_BUDGET);
    assert!(waits.is_sorted() && waits[1] > waits[0]);
    assert_eq!(waits[11], LONGEST_RETRY);

    assert!(retry.settle(Ok(Ok(Shown::Whole)), started));
    assert_eq!(retry.at(), None);
}
