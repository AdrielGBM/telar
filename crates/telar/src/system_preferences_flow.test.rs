//! The platform's snapshot reaching an application through the real runner: headless platform in, facade store and application hooks out.

#[path = "test_common.rs"]
mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use common::FillApp;
use platform_headless::HeadlessPlatform;
use telar::backend::run_with_platform;
use telar::{
    App, AppConfig, AppPathsProvider, Color, ColorScheme, LayoutItem, LocalDate, NoPaths,
    SystemPreferences, peek_system_preferences,
};

struct Recorder {
    fill: FillApp,
    mode_in_frame: Rc<RefCell<Option<String>>>,
    snapshots: Rc<RefCell<Vec<SystemPreferences>>>,
    seen_at_build: Rc<RefCell<Option<SystemPreferences>>>,
    reduced_motion_at_build: Rc<RefCell<Option<Option<bool>>>>,
    today_at_build: Rc<RefCell<Option<Option<LocalDate>>>>,
}

impl App for Recorder {
    fn root(&self) -> Box<dyn LayoutItem> {
        *self.seen_at_build.borrow_mut() = Some(peek_system_preferences());
        *self.reduced_motion_at_build.borrow_mut() = Some(telar::use_reduced_motion());
        *self.today_at_build.borrow_mut() = Some(telar::use_today());
        self.fill.root()
    }

    fn on_frame(&mut self, _ctx: &mut telar::AppContext) {
        *self.mode_in_frame.borrow_mut() =
            telar::peek_thread_mode().map(|mode| mode.name().to_string());
    }

    fn on_system_preferences(&self, preferences: &SystemPreferences) {
        self.snapshots.borrow_mut().push(preferences.clone());
    }
}

fn run(preferences: SystemPreferences) -> Recorder {
    run_on(HeadlessPlatform::new(8, 8).with_system_preferences(preferences))
}

fn run_on(platform: HeadlessPlatform) -> Recorder {
    let recorder = Recorder {
        fill: FillApp {
            color: Color::from_rgb_u8(1, 2, 3),
        },
        mode_in_frame: Rc::default(),
        snapshots: Rc::default(),
        seen_at_build: Rc::default(),
        reduced_motion_at_build: Rc::default(),
        today_at_build: Rc::default(),
    };
    let observed = Recorder {
        fill: FillApp {
            color: Color::from_rgb_u8(1, 2, 3),
        },
        mode_in_frame: recorder.mode_in_frame.clone(),
        snapshots: recorder.snapshots.clone(),
        seen_at_build: recorder.seen_at_build.clone(),
        reduced_motion_at_build: recorder.reduced_motion_at_build.clone(),
        today_at_build: recorder.today_at_build.clone(),
    };
    let day = telar::register_mode("day", || {});
    let night = telar::register_mode("night", || {});
    telar::follow_system_scheme(&day, &night);
    run_with_platform::<_, _, ()>(
        platform,
        AppConfig::default(),
        Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        recorder,
        telar::AppIdentity::new(
            "telar-system-preferences-test",
            telar::AppId::for_package("telar-system-preferences-test"),
        ),
    )
    .expect("headless run failed");
    observed
}

#[test]
fn the_tree_is_built_already_knowing_the_preferences() {
    let declared = SystemPreferences {
        color_scheme: Some(ColorScheme::Dark),
        reduced_motion: Some(true),
        high_contrast: Some(false),
        locales: vec![telar::locale_tag!("es-CL"), telar::locale_tag!("en")],
        regional: "fw-sat-hc-c12".parse().expect("regional preferences"),
        text_scale: telar::TextScale::new(1.25).expect("a scale above zero"),
        today: LocalDate::new(2031, 12, 31),
    };
    let observed = run(declared.clone());
    assert_eq!(observed.seen_at_build.borrow().as_ref(), Some(&declared));
    assert_eq!(*observed.snapshots.borrow(), [declared]);
    assert_eq!(
        observed.mode_in_frame.borrow().as_deref(),
        Some("night"),
        "the theme followed the scheme by the first frame"
    );
}

#[test]
fn an_unknown_scheme_leaves_the_theme_on_its_default() {
    let observed = run(SystemPreferences {
        locales: vec![telar::locale_tag!("fr")],
        ..SystemPreferences::default()
    });
    assert_eq!(observed.mode_in_frame.borrow().as_deref(), Some("day"));
    assert_eq!(observed.snapshots.borrow().len(), 1);
}

#[test]
fn the_apps_reduced_motion_override_outlasts_the_systems_snapshot() {
    telar::set_reduced_motion_override(Some(false));
    let observed = run(SystemPreferences {
        reduced_motion: Some(true),
        ..SystemPreferences::default()
    });
    telar::set_reduced_motion_override(None);
    assert_eq!(
        *observed.reduced_motion_at_build.borrow(),
        Some(Some(false))
    );
    assert_eq!(
        observed
            .seen_at_build
            .borrow()
            .as_ref()
            .map(|p| p.reduced_motion),
        Some(Some(true)),
        "the snapshot still says what the system reported"
    );
}

#[test]
fn a_headless_run_left_alone_is_on_a_fixed_date() {
    let observed = run_on(HeadlessPlatform::new(8, 8));
    assert_eq!(
        *observed.today_at_build.borrow(),
        Some(LocalDate::new(2024, 3, 15))
    );
}
