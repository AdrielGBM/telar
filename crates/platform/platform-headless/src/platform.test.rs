use std::cell::RefCell;
use std::rc::Rc;

use platform_core::{
    AppAttention, ColorScheme, Connection, Event, EventHandler, MultiSurfacePlatform, Platform,
    PointerHover, SurfaceId, SystemPreferences, TextScale, Window, WindowConfig,
};

use super::HeadlessPlatform;
use crate::HeadlessWindow;

#[derive(Debug, PartialEq)]
enum Step {
    Preferences(SystemPreferences),
    Hover(PointerHover),
    Attention(AppAttention),
    Connection(Connection),
    Resumed,
}

struct Recorder(Rc<RefCell<Vec<Step>>>);

impl EventHandler<HeadlessWindow> for Recorder {
    fn on_resume(&mut self, _window: &HeadlessWindow) -> bool {
        self.0.borrow_mut().push(Step::Resumed);
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &HeadlessWindow) {
        match event {
            Event::SystemPreferencesChanged { preferences } => {
                self.0.borrow_mut().push(Step::Preferences(preferences))
            }
            Event::PointerHoverChanged { hover } => self.0.borrow_mut().push(Step::Hover(hover)),
            Event::AppAttentionChanged { attention } => {
                self.0.borrow_mut().push(Step::Attention(attention));
            }
            Event::ConnectionChanged { connection } => {
                self.0.borrow_mut().push(Step::Connection(connection));
            }
            _ => {}
        }
    }

    fn on_redraw(&mut self, _window: &HeadlessWindow) {}
}

fn declared() -> SystemPreferences {
    SystemPreferences {
        color_scheme: Some(ColorScheme::Dark),
        reduced_motion: Some(true),
        high_contrast: None,
        locales: vec![
            platform_core::locale_tag!("es"),
            platform_core::locale_tag!("en"),
        ],
        regional: "fw-mon".parse().expect("regional preferences"),
        text_scale: TextScale::new(1.25).expect("a scale above zero"),
        today: platform_core::LocalDate::new(2031, 12, 31),
    }
}

#[test]
fn declared_preferences_arrive_before_the_first_resume() {
    let log = Rc::new(RefCell::new(Vec::new()));
    HeadlessPlatform::new(4, 4)
        .with_system_preferences(declared())
        .run(WindowConfig::default(), Recorder(log.clone()))
        .unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Step::Preferences(declared()),
            Step::Hover(PointerHover::Available),
            Step::Attention(AppAttention::Focused),
            Step::Connection(Connection::Unknown),
            Step::Resumed
        ]
    );
}

#[test]
fn undeclared_preferences_are_unknown_but_for_a_fixed_date() {
    let log = Rc::new(RefCell::new(Vec::new()));
    HeadlessPlatform::new(4, 4)
        .run(WindowConfig::default(), Recorder(log.clone()))
        .unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Step::Preferences(SystemPreferences {
                today: platform_core::LocalDate::new(2024, 3, 15),
                ..SystemPreferences::default()
            }),
            Step::Hover(PointerHover::Available),
            Step::Attention(AppAttention::Focused),
            Step::Connection(Connection::Unknown),
            Step::Resumed
        ]
    );
}

#[test]
fn every_surface_is_told_before_it_resumes() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let factory_log = log.clone();
    HeadlessPlatform::new(4, 4)
        .with_system_preferences(declared())
        .with_pointer_hover(PointerHover::Unavailable)
        .with_attention(AppAttention::Visible)
        .with_connection(Connection::Offline)
        .run_surfaces(
            vec![
                (SurfaceId(1), WindowConfig::default()),
                (SurfaceId(2), WindowConfig::default()),
            ],
            move |_| Recorder(factory_log.clone()),
        )
        .unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Step::Preferences(declared()),
            Step::Hover(PointerHover::Unavailable),
            Step::Attention(AppAttention::Visible),
            Step::Connection(Connection::Offline),
            Step::Resumed,
            Step::Preferences(declared()),
            Step::Hover(PointerHover::Unavailable),
            Step::Attention(AppAttention::Visible),
            Step::Connection(Connection::Offline),
            Step::Resumed,
        ]
    );
}

/// What it hears of the application's end, and which window heard it.
struct Ending(SurfaceId, Rc<RefCell<Vec<(SurfaceId, &'static str)>>>);

impl EventHandler<HeadlessWindow> for Ending {
    fn on_resume(&mut self, _window: &HeadlessWindow) -> bool {
        true
    }

    fn on_event(&mut self, _event: Event, _at: web_time::Instant, _window: &HeadlessWindow) {}

    fn on_redraw(&mut self, _window: &HeadlessWindow) {}

    fn on_leaving(&mut self) {
        self.1.borrow_mut().push((self.0, "leaving"));
    }

    fn on_suspend(&mut self) {
        self.1.borrow_mut().push((self.0, "suspended"));
    }
}

#[test]
fn an_application_is_told_once_that_it_leaves_while_every_window_is_still_there() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let factory_log = log.clone();
    let (first, second) = (SurfaceId(1), SurfaceId(2));
    HeadlessPlatform::new(4, 4)
        .run_surfaces(
            vec![
                (first, WindowConfig::default()),
                (second, WindowConfig::default()),
            ],
            move |id| Ending(id, factory_log.clone()),
        )
        .unwrap();
    assert_eq!(
        *log.borrow(),
        [
            (first, "leaving"),
            (first, "suspended"),
            (second, "suspended")
        ]
    );
}

#[derive(Debug, PartialEq)]
enum Frame {
    Resized {
        event: (u32, u32),
        window: (u32, u32),
    },
    Drawn {
        window: (u32, u32),
    },
}

struct FrameLog(Rc<RefCell<Vec<Frame>>>);

impl EventHandler<HeadlessWindow> for FrameLog {
    fn on_resume(&mut self, _window: &HeadlessWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, window: &HeadlessWindow) {
        if let Event::WindowResized { width, height } = event {
            self.0.borrow_mut().push(Frame::Resized {
                event: (width, height),
                window: (window.width(), window.height()),
            });
        }
    }

    fn on_redraw(&mut self, window: &HeadlessWindow) {
        self.0.borrow_mut().push(Frame::Drawn {
            window: (window.width(), window.height()),
        });
    }
}

#[test]
fn each_scripted_resize_lands_before_its_frame_and_the_window_agrees() {
    let log = Rc::new(RefCell::new(Vec::new()));
    HeadlessPlatform::new(100, 50)
        .with_resizes([(300, 200), (40, 20)])
        .run(WindowConfig::default(), FrameLog(log.clone()))
        .unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Frame::Resized {
                event: (300, 200),
                window: (300, 200)
            },
            Frame::Drawn { window: (300, 200) },
            Frame::Resized {
                event: (40, 20),
                window: (40, 20)
            },
            Frame::Drawn { window: (40, 20) },
        ]
    );
}

fn at(path: &str) -> platform_core::Location {
    platform_core::LocationFormat::root().parse(path).unwrap()
}

#[test]
fn a_declared_location_is_what_the_app_opens_on_and_moves_are_recorded() {
    let sink = platform_core::HistorySink::default();
    let mut platform = HeadlessPlatform::new(4, 4)
        .record_location_into(sink.clone())
        .with_location([at("/"), at("/es")]);
    let mut source = platform
        .location_source()
        .expect("headless always has an address");
    assert_eq!(source.initial(), [at("/"), at("/es")]);
    source.push(&[at("/"), at("/es"), at("/es/a")]);
    assert_eq!(sink.lock().unwrap().len(), 3);
}

#[test]
fn an_undeclared_location_opens_the_app_at_its_root() {
    let mut source = HeadlessPlatform::new(4, 4).location_source().unwrap();
    assert!(source.initial().is_empty());
}

struct HistoryLog(Rc<RefCell<Vec<String>>>);

impl EventHandler<HeadlessWindow> for HistoryLog {
    fn on_resume(&mut self, _window: &HeadlessWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &HeadlessWindow) {
        if let Event::LocationChanged { history } = event {
            self.0
                .borrow_mut()
                .push(format!("moved to {}", history.len()));
        }
    }

    fn on_redraw(&mut self, _window: &HeadlessWindow) {
        self.0.borrow_mut().push("drawn".into());
    }
}

#[test]
fn each_scripted_location_change_lands_before_its_frame() {
    let log = Rc::new(RefCell::new(Vec::new()));
    HeadlessPlatform::new(4, 4)
        .with_location_changes([vec![at("/")], vec![at("/"), at("/a")]])
        .run(WindowConfig::default(), HistoryLog(log.clone()))
        .unwrap();
    assert_eq!(
        *log.borrow(),
        ["moved to 1", "drawn", "moved to 2", "drawn"]
    );
}

struct DrawTimes(Rc<RefCell<Vec<web_time::Instant>>>);

impl EventHandler<HeadlessWindow> for DrawTimes {
    fn on_resume(&mut self, _window: &HeadlessWindow) -> bool {
        true
    }

    fn on_event(&mut self, _event: Event, _at: web_time::Instant, _window: &HeadlessWindow) {}

    fn on_redraw(&mut self, window: &HeadlessWindow) {
        self.0.borrow_mut().push(window.now());
    }
}

fn steps(times: &[web_time::Instant]) -> Vec<std::time::Duration> {
    times.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

#[test]
fn a_run_lets_exactly_a_frame_pass_before_each_frame() {
    let times = Rc::new(RefCell::new(Vec::new()));
    HeadlessPlatform::new(4, 4)
        .with_frames(4)
        .run(WindowConfig::default(), DrawTimes(times.clone()))
        .unwrap();
    assert_eq!(steps(&times.borrow()), [super::FRAME_BUDGET; 3]);
}

#[test]
fn every_surface_of_a_run_reads_the_same_time() {
    let times = Rc::new(RefCell::new(Vec::new()));
    let factory_times = times.clone();
    HeadlessPlatform::new(4, 4)
        .with_frames(2)
        .run_surfaces(
            vec![
                (SurfaceId(1), WindowConfig::default()),
                (SurfaceId(2), WindowConfig::default()),
            ],
            move |_| DrawTimes(factory_times.clone()),
        )
        .unwrap();
    assert_eq!(
        steps(&times.borrow()),
        [
            std::time::Duration::ZERO,
            super::FRAME_BUDGET,
            std::time::Duration::ZERO
        ],
        "both surfaces draw each frame at one time, a frame after the last"
    );
}
