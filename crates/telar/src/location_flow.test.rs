//! The app's address through the real runner: a headless platform's declared history in, the moves the app makes out.

#[path = "test_common.rs"]
mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use common::FillApp;
use platform_headless::HeadlessPlatform;
use telar::backend::run_with_platform;
use telar::{
    Adoption, App, AppConfig, AppContext, AppPathsProvider, Color, HistoryFollower, HistorySink,
    LayoutItem, Location, LocationFormat, NoPaths, follow_location_history, location_history,
    push_location,
};

fn at(path: &str) -> Location {
    LocationFormat::root().parse(path).unwrap()
}

struct Walker {
    fill: FillApp,
    seen_at_build: Rc<RefCell<Vec<Location>>>,
    follower: Option<Rc<dyn HistoryFollower>>,
    goes_to: Option<Location>,
    went: Cell<bool>,
}

impl App for Walker {
    fn root(&self) -> Box<dyn LayoutItem> {
        *self.seen_at_build.borrow_mut() = location_history();
        if let Some(follower) = self.follower.clone() {
            follow_location_history(follower);
        }
        self.fill.root()
    }

    fn on_frame(&mut self, _ctx: &mut AppContext) {
        if let Some(location) = &self.goes_to
            && !self.went.replace(true)
        {
            push_location(location.clone());
        }
    }
}

fn run(platform: HeadlessPlatform, goes_to: Option<Location>) -> Vec<Location> {
    run_following(platform, goes_to, None)
}

fn run_following(
    platform: HeadlessPlatform,
    goes_to: Option<Location>,
    follower: Option<Rc<dyn HistoryFollower>>,
) -> Vec<Location> {
    let seen_at_build = Rc::new(RefCell::new(Vec::new()));
    let app = Walker {
        fill: FillApp {
            color: Color::from_rgb_u8(1, 2, 3),
        },
        seen_at_build: seen_at_build.clone(),
        follower,
        goes_to,
        went: Cell::new(false),
    };
    run_with_platform::<_, _, ()>(
        platform,
        AppConfig::default(),
        Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        app,
        telar::AppIdentity::new(
            "telar-location-test",
            telar::AppId::for_package("telar-location-test"),
        ),
    )
    .expect("headless run failed");
    seen_at_build.take()
}

#[test]
fn the_tree_is_built_already_standing_on_the_declared_location() {
    let seen = run(
        HeadlessPlatform::new(8, 8).with_location([at("/"), at("/es")]),
        None,
    );
    assert_eq!(seen, [at("/"), at("/es")]);
}

#[test]
fn a_move_the_app_makes_reaches_the_platform() {
    let sink = HistorySink::default();
    run(
        HeadlessPlatform::new(8, 8)
            .with_location([at("/es")])
            .record_location_into(sink.clone())
            .with_frames(2),
        Some(at("/es/projects")),
    );
    assert_eq!(*sink.lock().unwrap(), [at("/es"), at("/es/projects")]);
}

#[test]
fn the_platform_moving_by_itself_reaches_the_app() {
    run(
        HeadlessPlatform::new(8, 8)
            .with_location([at("/"), at("/a"), at("/b")])
            .with_location_changes([vec![at("/"), at("/a")]]),
        None,
    );
    assert_eq!(location_history(), [at("/"), at("/a")]);
}

/// Keeps a person on the page they are on, whatever the platform moves to.
struct Unsaved;

impl HistoryFollower for Unsaved {
    fn adopt(&self, _history: &[Location]) -> Adoption {
        Adoption::Held
    }

    fn push(&self, _location: &Location) -> bool {
        false
    }

    fn replace(&self, _location: &Location) -> bool {
        false
    }

    fn back(&self) -> bool {
        false
    }

    fn can_back(&self) -> bool {
        false
    }
}

#[test]
fn a_platform_whose_move_the_app_holds_is_sent_back_to_where_the_app_is() {
    let sink = HistorySink::default();
    let history = [at("/"), at("/a"), at("/b")];
    run_following(
        HeadlessPlatform::new(8, 8)
            .with_location(history.clone())
            .record_location_into(sink.clone())
            .with_location_changes([vec![at("/")]]),
        None,
        Some(Rc::new(Unsaved)),
    );
    assert_eq!(location_history(), history);
    assert_eq!(*sink.lock().unwrap(), history);
}
