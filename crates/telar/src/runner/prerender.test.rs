use std::cell::Cell;
use std::rc::Rc;

use platform_core::ColorScheme;

use super::*;
use crate::app_runtime::{AppRuntime, LocalApp};

#[test]
fn an_assumed_scheme_is_reported_as_the_platform_would() {
    let preferences = Preferences {
        color_scheme: Some(ColorScheme::Dark),
        reduced_motion: Some(true),
        high_contrast: None,
        locales: vec![crate::locale_tag!("es-CL")],
        regional: "fw-mon".parse().unwrap(),
    };
    let reported = peek_system_preferences(&preferences);
    assert_eq!(reported.color_scheme, Some(ColorScheme::Dark));
    assert_eq!(reported.reduced_motion, Some(true));
    assert_eq!(reported.high_contrast, None);
    assert_eq!(reported.locales, [crate::locale_tag!("es-CL")]);
    assert_eq!(reported.regional.to_string(), "fw-mon");
}

#[test]
fn a_page_is_opened_at_its_location_in_its_locale() {
    let page = PageRequest::At {
        location: PageLocation {
            segments: vec!["acts".to_string(), "2".to_string()],
            locale: Some(crate::locale_tag!("es")),
        },
    };
    assert_eq!(
        location_of(&page),
        Location::root()
            .segment("acts")
            .segment("2")
            .with_locale(crate::locale_tag!("es"))
    );
}

#[test]
fn the_page_for_no_page_stands_where_no_route_reads() {
    let location = location_of(&PageRequest::NotFound);
    assert_eq!(location.segments().len(), 1);
    assert!(location.segments()[0].starts_with('\u{0}'));
}

#[cfg(unix)]
#[test]
fn a_page_is_never_written_through_something_already_at_its_path() {
    let dir = std::env::temp_dir().join(format!("telar_prerender_new_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let victim = dir.join("victim");
    std::fs::write(&victim, b"keep").unwrap();
    let planted = dir.join("page-0.json");
    std::os::unix::fs::symlink(&victim, &planted).unwrap();

    let through_link = write_new(&planted, b"{}");
    let fresh = write_new(&dir.join("page-1.json"), b"{}");
    let kept = std::fs::read(&victim).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(through_link.is_err());
    assert!(fresh.is_ok());
    assert_eq!(kept, b"keep");
}

/// A page whose one rectangle fades in from the moment it mounts, telling the test what it reached.
struct FadingIn(Rc<Cell<Option<motion_core::Animated<f32>>>>);

impl App for FadingIn {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let fade = motion_core::Animated::new(
            0.0f32,
            motion_core::tween(FADE, motion_core::Easing::Linear),
        );
        fade.retarget(1.0);
        self.0.set(Some(fade));
        Box::new(
            ui_core::Rectangle::new(
                layout_core::LayoutStyle::new().width(10.0).height(10.0),
                move || {
                    renderer_core::RectStyle::filled(
                        renderer_core::Color::rgba(1.0, 1.0, 1.0, fade.get()),
                        0.0,
                    )
                },
            )
            .expect("a rectangle builds"),
        )
    }
}

/// A page with something that turns for as long as it is shown beside one that fades in, as a list that is still loading has.
struct Loading {
    fading: FadingIn,
    turning: Cell<Option<motion_core::Keyframes<f32>>>,
}

impl App for Loading {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        let faded = self.fading.root();
        let turning = motion_core::Keyframes::new(0.0f32)
            .then(1.0, FADE * 3, motion_core::Easing::Linear)
            .start(motion_core::Repeat::Loop);
        let shown = turning.clone();
        self.turning.set(Some(turning));
        let turned = ui_core::Rectangle::new(
            layout_core::LayoutStyle::new().width(10.0).height(10.0),
            move || {
                let shade = renderer_core::Color::rgba(shown.get(), 0.0, 0.0, 1.0);
                renderer_core::RectStyle::filled(shade, 0.0)
            },
        );
        let children: Vec<Box<dyn ui_core::LayoutItem>> =
            vec![faded, Box::new(turned.expect("a rectangle builds"))];
        let both = ui_core::Container::new(layout_core::LayoutStyle::new(), children);
        Box::new(both.expect("a container builds"))
    }
}

/// The browser's first tree has every motion where a time scale of nothing leaves it, so the page is written with one that never ends there too.
#[test]
fn a_motion_with_no_end_does_not_keep_a_page_from_settling() {
    let fade = Rc::new(Cell::new(None));
    let mut app = LocalApp(Loading {
        fading: FadingIn(Rc::clone(&fade)),
        turning: Cell::new(None),
    });
    let tree = app.mount();
    let started = reactive_core::thread_clock_now();
    let settled = settle(&mut app, tree.as_ref(), std::time::Duration::ZERO);
    assert!(settled.is_still);
    let took = reactive_core::thread_clock_now() - started;
    assert!(
        took < FADE * 2,
        "it waits for what ends alone, not {took:?}"
    );
    assert_eq!(fade.get().expect("mounted").get(), 1.0);
    assert_eq!(app.0.turning.take().expect("mounted").get(), 1.0);
}

const FADE: std::time::Duration = std::time::Duration::from_millis(200);

/// A prerender lets a frame's time pass before each frame, so a page that animates as it mounts is written where its animation ends, however fast the machine composes the frames.
#[test]
fn a_page_animating_as_it_mounts_is_written_where_its_animation_ends() {
    let fade = Rc::new(Cell::new(None));
    let mut app = LocalApp(FadingIn(Rc::clone(&fade)));
    let tree = app.mount();
    let started = reactive_core::thread_clock_now();

    let settled = settle(&mut app, tree.as_ref(), std::time::Duration::ZERO);
    assert!(settled.is_still, "the page settles");
    assert_eq!(fade.get().expect("mounted").get(), 1.0);
    assert!(reactive_core::thread_clock_now() - started >= FADE);
}
