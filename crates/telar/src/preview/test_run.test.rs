use preview_harness::Runner;

use super::*;
use crate::preview::PreviewContext;
use crate::preview::host::speak_the_app_language;
use crate::{Container, LayoutError, LayoutItem, LayoutStyle};

fn empty(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(Box::new(Container::new(LayoutStyle::new(), Vec::new())?))
}

fn checked(entry: PreviewEntry, a11y: A11yLevel) -> CellReport {
    let mut options = TestOptions::default();
    options.a11y = a11y;
    let mut run =
        Runner::drawing(&options, DeclaredFaces::default()).check(&[entry], &Matrices::default());
    run.previews.remove(0).cells.remove(0)
}

fn greeting(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = crate::Text::declaring(|| String::from("Hello"), LayoutStyle::new(), |t| t)?;
    Ok(Box::new(Container::new(
        LayoutStyle::new(),
        vec![Box::new(text)],
    )?))
}

fn missing_lang(report: &CellReport) -> usize {
    report
        .a11y
        .violations
        .iter()
        .filter(|finding| finding.rule == "missing-lang")
        .count()
}

#[test]
fn a_run_names_the_language_of_a_canvas_that_names_none() {
    let entry = PreviewEntry::new("demo--greeting--plain", "greeting", "plain", greeting);
    assert_eq!(missing_lang(&checked(entry, A11yLevel::Warn)), 1);
    speak_the_app_language();
    assert_eq!(
        i18n_core::peek_locale().as_ref(),
        Some(i18n_core::default_locale())
    );
    assert_eq!(missing_lang(&checked(entry, A11yLevel::Warn)), 0);
}

#[test]
fn a_run_keeps_the_language_the_app_chose() {
    i18n_core::set_locale(crate::locale_tag!("es"));
    speak_the_app_language();
    assert_eq!(i18n_core::peek_locale(), Some(crate::locale_tag!("es")));
}

fn panics_when_torn_down(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    crate::on_cleanup(|| panic!("the subscription outlived its canvas"));
    empty(ctx)
}

#[test]
fn a_panic_while_a_preview_is_torn_down_fails_its_cell() {
    let cell = checked(
        PreviewEntry::new(
            "demo--leaky--plain",
            "leaky",
            "plain",
            panics_when_torn_down,
        ),
        A11yLevel::Off,
    );
    assert_eq!(cell.build.status, CheckStatus::Passed);
    assert!(!cell.passed);
    assert_eq!(
        cell.details(),
        ["teardown: panicked: the subscription outlived its canvas"]
    );
}

#[test]
fn a_preview_torn_down_cleanly_passes_its_teardown() {
    let cell = checked(
        PreviewEntry::new("demo--card--plain", "card", "plain", empty),
        A11yLevel::Off,
    );
    assert_eq!(cell.teardown.status, CheckStatus::Passed);
    assert!(cell.passed, "{cell:?}");
}
