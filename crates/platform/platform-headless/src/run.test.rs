use platform_core::{EventHandler, Key, KeyPress, NamedKey, Platform};

use super::*;
use crate::{KeyStep, PointerStep, WindowStep};

/// Says what it hears and when, asks for a frame a second after the last key, and for its window to close at Escape.
struct Listener {
    heard: Rc<RefCell<Vec<String>>>,
    opened: Instant,
    due: Option<Instant>,
    closing: bool,
}

impl EventHandler<HeadlessWindow> for Listener {
    fn on_resume(&mut self, window: &HeadlessWindow) -> bool {
        self.opened = window.now();
        self.heard.borrow_mut().push(String::from("resumed"));
        true
    }

    fn on_event(&mut self, event: Event, at: Instant, window: &HeadlessWindow) {
        let after = at.saturating_duration_since(self.opened).as_millis();
        let said = match event {
            Event::KeyPressed(KeyPress { key, .. }) => {
                self.due = Some(window.now() + Duration::from_secs(1));
                self.closing = key == Key::Named(NamedKey::Escape);
                format!("{key:?} after {after} ms")
            }
            Event::WindowResized { width, height } => format!("{width}×{height}"),
            _ => return,
        };
        self.heard.borrow_mut().push(said);
    }

    fn on_redraw(&mut self, _window: &HeadlessWindow) {}

    fn on_suspend(&mut self) {
        self.heard.borrow_mut().push(String::from("suspended"));
    }

    fn about_to_wait(&mut self) -> Option<Instant> {
        self.due
    }

    fn take_exit_request(&mut self) -> bool {
        std::mem::take(&mut self.closing)
    }
}

type Heard = Rc<RefCell<Vec<String>>>;

fn listen_on(platform: HeadlessPlatform) -> (Result<(), PlatformError>, Heard) {
    let heard = Heard::default();
    let listener = Listener {
        heard: Rc::clone(&heard),
        opened: Instant::now(),
        due: None,
        closing: false,
    };
    (platform.run(WindowConfig::default(), listener), heard)
}

fn kept_on(platform: HeadlessPlatform) -> (HeadlessRun, Heard) {
    let sink = RunSink::default();
    let (started, heard) = listen_on(platform.with_frames(3).keep_run_in(Rc::clone(&sink)));
    started.unwrap();
    (sink.take().expect("the run was kept"), heard)
}

fn kept() -> (HeadlessRun, Heard) {
    kept_on(HeadlessPlatform::new(40, 20))
}

fn strike(surface: SurfaceId, key: NamedKey) -> KeyStep {
    KeyStep::Press {
        surface,
        key: Key::Named(key),
    }
}

#[test]
fn a_kept_run_waits_for_its_turns_and_ends_when_it_is_let_go() {
    let (mut run, heard) = kept();
    assert_eq!(*heard.borrow(), ["resumed"]);

    assert_eq!(run.turn(Duration::from_millis(500)), None);
    run.seat().script([strike(run.surface(), NamedKey::Enter)]);
    let due = run.turn(Duration::from_millis(100)).unwrap();
    assert_eq!(due - run.window().now(), Duration::from_millis(900));
    drop(run);
    assert_eq!(
        *heard.borrow(),
        ["resumed", "Named(Enter) after 500 ms", "suspended"]
    );
}

#[test]
fn a_new_size_reaches_the_app_in_the_next_turn() {
    let (mut run, heard) = kept();
    run.resize(80, 60);
    run.turn(Duration::ZERO);
    assert_eq!(heard.borrow().last().unwrap(), "80×60");
    assert_eq!((run.window().width(), run.window().height()), (80, 60));
}

#[test]
fn what_the_seat_does_is_handled_with_no_time_passing() {
    let (mut run, heard) = kept();
    let opened = run.window().now();
    run.perform([
        strike(run.surface(), NamedKey::Enter),
        strike(run.surface(), NamedKey::Tab),
    ])
    .unwrap();
    assert_eq!(run.window().now(), opened);
    assert_eq!(
        *heard.borrow(),
        [
            "resumed",
            "Named(Enter) after 0 ms",
            "Named(Tab) after 0 ms"
        ]
    );
}

/// The pointer leaving a window waits for that window's run, which on the same thread is taking no turns.
#[test]
fn a_step_for_a_run_that_is_not_taking_turns_fails_rather_than_waiting_for_ever() {
    let seat = HeadlessSeat::new();
    let on_seat = |surface| {
        HeadlessPlatform::new(40, 20)
            .with_seat(seat.clone())
            .with_surface_id(surface)
    };
    let (mut one, _) = kept_on(on_seat(SurfaceId(1)));
    let (mut other, _) = kept_on(on_seat(SurfaceId(2)));
    let over = |surface| PointerStep::Move {
        surface,
        x: 1.0,
        y: 1.0,
    };
    one.perform([over(SurfaceId(1))]).unwrap();
    let stalled = other.perform([over(SurfaceId(2))]).unwrap_err();
    assert_eq!(stalled.0, seat_stalled().0);
}

#[test]
fn a_run_ends_when_its_app_closes_its_window() {
    let (mut run, heard) = kept();
    let surface = run.surface();
    run.perform([
        strike(surface, NamedKey::Escape),
        strike(surface, NamedKey::Enter),
    ])
    .unwrap();
    assert!(run.has_closed());
    assert_eq!(run.turn(Duration::from_secs(5)), None);
    assert_eq!(
        *heard.borrow(),
        ["resumed", "Named(Escape) after 0 ms"],
        "nothing reaches it once it closed"
    );
}

#[test]
fn a_run_played_to_its_end_stops_where_its_app_closes_its_window() {
    let seat = HeadlessSeat::new();
    seat.script([strike(SurfaceId(0), NamedKey::Escape)]);
    let platform =
        HeadlessPlatform::new(40, 20)
            .with_seat(seat)
            .with_resizes([(40, 20), (60, 20), (80, 20)]);
    let (played, heard) = listen_on(platform);
    played.unwrap();
    assert_eq!(
        *heard.borrow(),
        ["resumed", "40×20", "Named(Escape) after 0 ms", "suspended"]
    );
}

#[test]
fn a_window_the_person_closes_goes_unless_its_app_keeps_it() {
    /// Keeps its window open the first time it is asked to close.
    #[derive(Default)]
    struct Unsaved(bool);

    impl EventHandler<HeadlessWindow> for Unsaved {
        fn on_resume(&mut self, _window: &HeadlessWindow) -> bool {
            true
        }
        fn on_event(&mut self, _event: Event, _at: Instant, _window: &HeadlessWindow) {}
        fn on_redraw(&mut self, _window: &HeadlessWindow) {}
        fn on_close_requested(&mut self, _window: &HeadlessWindow) -> bool {
            std::mem::replace(&mut self.0, true)
        }
    }

    let sink = RunSink::default();
    let platform = HeadlessPlatform::new(40, 20).keep_run_in(Rc::clone(&sink));
    let started = platform.run(WindowConfig::default(), Unsaved::default());
    started.unwrap();
    let mut run = sink.take().expect("the run was kept");
    let close = WindowStep::Close {
        surface: run.surface(),
    };
    run.perform([close.clone()]).unwrap();
    assert!(!run.has_closed());
    run.perform([close.clone()]).unwrap();
    assert!(run.has_closed());

    let (mut run, heard) = kept();
    run.perform([close]).unwrap();
    assert!(run.has_closed(), "an app that says nothing is closed");
    drop(run);
    assert_eq!(*heard.borrow(), ["resumed", "suspended"]);
}
