//! Closing a window through the real runner: by the person, out of the app's reach, and by the app's own button.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use platform_headless::{
    HeadlessPlatform, HeadlessRun, HeadlessSeat, PointerStep, RunSink, SeatStep, WindowStep,
};
use telar::backend::{SurfaceId, run_multi_with_platform, run_with_platform};
use telar::{
    App, AppConfig, AppIdentity, AppPathsProvider, LayoutItem, LayoutStyle, Leave, LeaveCause,
    NoPaths, PointerButton, RectStyle, SizeDimension, StyledContainer, WindowConfig, hold_leave,
    on_cleanup, reset_layout_runtime,
};

type Questions = Rc<RefCell<Vec<Leave>>>;

/// A window whose left half closes it, with work that may be unsaved.
#[derive(Clone, Default)]
struct Editor {
    name: &'static str,
    is_saved: Rc<Cell<bool>>,
    questions: Questions,
    /// What became of it and of any other that shares this, in order.
    said: Rc<RefCell<Vec<String>>>,
}

impl App for Editor {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        let (is_saved, questions) = (self.is_saved.clone(), self.questions.clone());
        let say = |what: &str| {
            let (said, what) = (self.said.clone(), format!("{} {what}", self.name));
            move || said.borrow_mut().push(what.clone())
        };
        let asked = say("asked");
        hold_leave(
            move || !is_saved.get(),
            move |leave| {
                asked();
                questions.borrow_mut().push(leave);
            },
        );
        on_cleanup(say("gone"));
        let half = LayoutStyle::new()
            .width(SizeDimension::Percent(0.5))
            .height(SizeDimension::Percent(1.0));
        let button = StyledContainer::new(half, |_| RectStyle::default(), vec![]).unwrap();
        Box::new(button.on_press(|_| telar::window::close()))
    }
}

fn identity() -> AppIdentity {
    AppIdentity::new(
        "telar-close-test",
        telar::AppId::for_package("telar-close-test"),
    )
}

fn open(editor: &Editor) -> HeadlessRun {
    let kept = RunSink::default();
    run_with_platform::<_, _, ()>(
        HeadlessPlatform::new(200, 100).keep_run_in(kept.clone()),
        AppConfig::default(),
        Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        editor.clone(),
        identity(),
    )
    .expect("the run starts");
    kept.take().expect("the run was kept")
}

fn close(surface: SurfaceId) -> SeatStep {
    WindowStep::Close { surface }.into()
}

fn press(x: f64) -> [SeatStep; 2] {
    let press = PointerStep::Press {
        surface: SurfaceId(0),
        x,
        y: 20.0,
        button: PointerButton::Primary,
        count: None,
    };
    [press.into(), PointerStep::Release.into()]
}

/// Whether the window is still open once the person did `steps`.
fn stays_open(run: &mut HeadlessRun, steps: impl IntoIterator<Item = SeatStep>) -> bool {
    run.perform(steps).unwrap();
    !run.has_closed()
}

const WINDOW: SurfaceId = SurfaceId(0);

#[test]
fn a_window_with_work_to_lose_closes_once_the_person_chose_to() {
    let editor = Editor::default();
    let mut run = open(&editor);
    assert!(stays_open(&mut run, [close(WINDOW)]));
    let leave = editor.questions.take().pop().expect("it was asked");
    assert_eq!(leave.cause(), LeaveCause::Window);
    leave.go();
    run.draw();
    assert!(run.has_closed());
}

#[test]
fn a_window_with_nothing_to_lose_closes_at_once() {
    let editor = Editor::default();
    editor.is_saved.set(true);
    let mut run = open(&editor);
    assert!(!stays_open(&mut run, [close(WINDOW)]));
    assert!(editor.questions.borrow().is_empty());
}

#[test]
fn the_app_s_own_close_button_asks_as_the_system_s_does() {
    let editor = Editor::default();
    let mut run = open(&editor);
    assert!(stays_open(&mut run, press(20.0)));
    assert!(stays_open(&mut run, press(20.0)), "however often");
    assert_eq!(editor.questions.borrow().len(), 2);

    editor.is_saved.set(true);
    assert!(!stays_open(&mut run, press(20.0)));
}

#[test]
fn a_window_whose_question_is_up_asks_again_however_often_it_is_closed() {
    let editor = Editor::default();
    let mut run = open(&editor);
    assert!(stays_open(&mut run, [close(WINDOW)]));
    assert!(stays_open(&mut run, [close(WINDOW), close(WINDOW)]));

    let questions = editor.questions.take();
    let [earlier @ .., last] = &questions[..] else {
        panic!("it was asked");
    };
    assert_eq!(earlier.len(), 2);
    earlier.iter().for_each(Leave::go);
    run.draw();
    assert!(!run.has_closed(), "an earlier answer leaves nowhere");
    last.go();
    run.draw();
    assert!(run.has_closed());
}

#[test]
fn a_question_nobody_kept_lets_the_second_request_close() {
    let editor = Editor::default();
    let mut run = open(&editor);
    assert!(stays_open(&mut run, [close(WINDOW)]));
    editor.questions.take();
    let moved = PointerStep::Move {
        surface: WINDOW,
        x: 150.0,
        y: 20.0,
    };
    assert!(!stays_open(&mut run, [moved.into(), close(WINDOW)]));
    assert!(editor.questions.borrow().is_empty(), "nothing asked again");
}

#[test]
fn a_question_let_go_of_by_something_done_in_the_window_is_asked_again() {
    let editor = Editor::default();
    let mut run = open(&editor);
    assert!(stays_open(&mut run, [close(WINDOW)]));
    editor.questions.take();
    assert!(stays_open(&mut run, press(150.0)));
    assert!(stays_open(&mut run, [close(WINDOW)]));
    assert_eq!(editor.questions.borrow().len(), 1);
}

#[test]
fn a_question_that_panics_leaves_the_second_request_a_way_out() {
    #[derive(Default)]
    struct Broken;

    impl App for Broken {
        fn root(&self) -> Box<dyn LayoutItem> {
            reset_layout_runtime();
            hold_leave(|| true, |_| panic!("the question could not be built"));
            Box::new(
                StyledContainer::new(LayoutStyle::new(), |_| RectStyle::default(), vec![]).unwrap(),
            )
        }
    }

    let kept = RunSink::default();
    let platform = HeadlessPlatform::new(200, 100).keep_run_in(kept.clone());
    let paths = Arc::new(NoPaths) as Arc<dyn AppPathsProvider>;
    run_with_platform::<_, _, ()>(platform, AppConfig::default(), paths, Broken, identity())
        .expect("the run starts");
    let mut run = kept.take().expect("the run was kept");
    let first = std::panic::AssertUnwindSafe(|| run.perform([close(WINDOW)]));
    assert!(std::panic::catch_unwind(first).is_err());
    assert!(!stays_open(&mut run, [close(WINDOW)]));
}

#[test]
fn closing_one_window_of_two_asks_about_its_own_work() {
    const NOTES: SurfaceId = SurfaceId(1);
    const PLAYER: SurfaceId = SurfaceId(2);
    let notes = Editor {
        name: "notes",
        ..Editor::default()
    };
    let player = Editor {
        name: "player",
        is_saved: Rc::new(Cell::new(true)),
        said: notes.said.clone(),
        ..Editor::default()
    };
    let said = notes.said.clone();
    let seat = HeadlessSeat::new();
    seat.script([close(PLAYER), close(NOTES)]);
    let window = || {
        AppConfig::from(WindowConfig {
            width: 200,
            height: 100,
            ..WindowConfig::default()
        })
    };
    run_multi_with_platform(
        HeadlessPlatform::new(1, 1).with_seat(seat),
        vec![(NOTES, window()), (PLAYER, window())],
        |_| Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        move |id| {
            if id == NOTES {
                notes.clone()
            } else {
                player.clone()
            }
        },
        identity(),
    )
    .expect("the two windows run");
    assert_eq!(*said.borrow(), ["player gone", "notes asked", "notes gone"]);
}
