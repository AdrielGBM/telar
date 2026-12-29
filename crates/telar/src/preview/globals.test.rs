use super::*;
use std::cell::Cell;

use crate::{Container, LayoutStyle};

#[test]
fn new_globals_set_nothing() {
    let globals = Globals::new();
    assert_eq!(globals.mode().get(), None);
    assert_eq!(globals.locale().get(), None);
    assert_eq!(globals.direction().get(), None);
    assert_eq!(globals.viewport().get(), None);
    assert_eq!(globals.background().get(), None);
    assert_eq!(globals.high_contrast().get(), None);
    assert_eq!(globals.safe_area().get(), Insets::default());
}

#[test]
fn a_preview_env_seeds_what_it_names() {
    let dark = crate::register_mode("dark", || {});
    let env = PreviewEnv::NONE
        .mode("dark")
        .locale(const { &crate::locale_tag!("ar") })
        .direction(Direction::Rtl)
        .viewport(390.0, 844.0)
        .background(Color::rgba(0.0, 0.0, 0.0, 1.0))
        .high_contrast(true)
        .safe_area(Insets::new(47.0, 0.0, 34.0, 0.0));
    let globals = Globals::seeded(&env).unwrap();
    assert_eq!(globals.high_contrast().get(), Some(true));
    assert_eq!(globals.safe_area().get(), Insets::new(47.0, 0.0, 34.0, 0.0));
    assert_eq!(globals.mode().get(), Some(dark));
    assert_eq!(globals.locale().get(), Some(crate::locale_tag!("ar")));
    assert_eq!(globals.direction().get(), Some(Direction::Rtl));
    assert_eq!(globals.viewport().get(), Some(Size::new(390.0, 844.0)));
    assert_eq!(
        globals.background().get(),
        Some(Color::rgba(0.0, 0.0, 0.0, 1.0))
    );
}

#[test]
fn seeding_leaves_what_the_env_does_not_name_as_the_host_set_it() {
    let dark = crate::register_mode("dark", || {});
    let globals = Globals::new();
    globals.locale().set(Some(crate::locale_tag!("es")));
    globals.safe_area().set(Insets::new(20.0, 0.0, 0.0, 0.0));
    globals.seed(&PreviewEnv::NONE.mode("dark")).unwrap();
    assert_eq!(globals.mode().get(), Some(dark));
    assert_eq!(globals.locale().get(), Some(crate::locale_tag!("es")));
    assert_eq!(globals.safe_area().get(), Insets::new(20.0, 0.0, 0.0, 0.0));
}

#[test]
fn a_preview_env_naming_an_unregistered_mode_is_refused_by_name_and_seeds_nothing() {
    let globals = Globals::new();
    let error = globals
        .seed(
            &PreviewEnv::NONE
                .mode("drak")
                .locale(const { &crate::locale_tag!("ar") }),
        )
        .unwrap_err();
    assert_eq!(error, crate::UnknownMode("drak".to_string()));
    assert_eq!(globals.mode().get(), None);
    assert_eq!(globals.locale().get(), None);
}

#[test]
fn a_canvas_follows_the_globals() {
    crate::reset_layout_runtime();
    let globals = Globals::new();
    let canvas = in_globals(globals)
        .canvas(Size::new(100.0, 100.0), empty)
        .unwrap();
    assert_eq!(canvas.direction(), None);

    let dark = crate::register_mode("dark", || {});
    globals.mode().set(Some(dark.clone()));
    globals.direction().set(Some(Direction::Rtl));
    globals.locale().set(Some(crate::locale_tag!("ar")));
    globals.high_contrast().set(Some(true));
    globals.viewport().set(Some(Size::new(390.0, 844.0)));
    globals.safe_area().set(Insets::new(47.0, 0.0, 34.0, 0.0));
    assert_eq!(canvas.mode(), Some(dark));
    assert_eq!(canvas.direction(), Some(Direction::Rtl));
    assert_eq!(canvas.locale(), Some(crate::locale_tag!("ar")));
    assert_eq!(canvas.high_contrast(), Some(true));
    assert_eq!(canvas.size(), Size::new(390.0, 844.0));
    assert_eq!(canvas.safe_area(), Insets::new(47.0, 0.0, 34.0, 0.0));

    globals.mode().set(None);
    globals.direction().set(None);
    globals.high_contrast().set(None);
    assert_eq!(canvas.direction(), None);
    assert_eq!(canvas.mode(), None);
    assert_eq!(canvas.high_contrast(), None);
}

#[test]
fn a_canvas_is_built_in_the_globals_it_starts_with() {
    crate::reset_layout_runtime();
    let globals = Globals::seeded(
        &PreviewEnv::NONE
            .direction(Direction::Rtl)
            .locale(const { &crate::locale_tag!("ar") }),
    )
    .unwrap();
    globals.safe_area().set(Insets::new(47.0, 0.0, 34.0, 0.0));
    let built_in = Rc::new(Cell::new(None));
    let seen = Rc::clone(&built_in);
    let _canvas = in_globals(globals)
        .canvas(Size::new(100.0, 100.0), move || {
            seen.set(Some((
                crate::peek_direction(),
                crate::peek_locale(),
                crate::use_safe_area_insets(),
            )));
            empty()
        })
        .unwrap();
    assert_eq!(
        built_in.take(),
        Some((
            Direction::Rtl,
            Some(crate::locale_tag!("ar")),
            Insets::new(47.0, 0.0, 34.0, 0.0)
        ))
    );
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Names;

impl crate::Fetch for Names {
    type Data = &'static str;
    type Error = std::convert::Infallible;

    async fn fetch(self) -> Result<&'static str, std::convert::Infallible> {
        Ok("From the server")
    }
}

#[test]
fn what_one_canvas_holds_of_a_server_is_not_what_another_shows() {
    crate::reset_layout_runtime();
    let preview = in_globals(Globals::new());
    let held = |given: Option<&'static str>| {
        let seen = Rc::new(Cell::new(None));
        let shown = Rc::clone(&seen);
        let canvas = preview.canvas(Size::new(100.0, 100.0), move || {
            if let Some(name) = given {
                crate::remote_cache().set(Names, name);
            }
            shown.set(crate::remote_cache().peek(&Names));
            empty()
        });
        (canvas.unwrap(), seen.take().as_deref().copied())
    };
    let (_one, given) = held(Some("Ada"));
    assert_eq!(given, Some("Ada"));
    assert_eq!(held(None).1, None);
    assert_eq!(crate::remote_cache().peek(&Names), None);
}

fn empty() -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(Box::new(Container::new(LayoutStyle::new(), Vec::new())?))
}

fn in_globals(globals: Globals) -> crate::preview::PreviewContext {
    crate::preview::PreviewContext::default().with_globals(globals)
}
