//! The catalog's own plays and accessibility checks, mounted the way the workshop mounts them.

use telar::Direction;
use telar::preview::a11y::Severity;
use telar::preview::{Play, PreviewEntry};

fn failures(
    shown: impl Fn(PreviewEntry) -> PreviewEntry,
    check: impl Fn(&mut Play) -> Vec<String>,
) -> Vec<String> {
    telar::testing::install_test_face();
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        keyboard: telar::KeyboardConvention::Pc,
        ..telar::SurfaceConventions::default()
    });
    telar_components::telar_all_previews()
        .into_iter()
        .filter_map(|entry| {
            let entry = shown(entry.locale(const { &telar::locale_tag!("en") }));
            let mut play = Play::mount(&entry)
                .unwrap_or_else(|error| panic!("`{}` does not mount: {error}", entry.id));
            let found = check(&mut play);
            (!found.is_empty()).then(|| format!("{}:\n  {}", entry.id, found.join("\n  ")))
        })
        .collect()
}

fn failed_steps(play: &mut Play) -> Vec<String> {
    match play.run() {
        Ok(()) => Vec::new(),
        Err(_) => play
            .steps()
            .iter()
            .map(|step| match &step.outcome {
                Ok(()) => format!("ok    {}", step.action),
                Err(error) => format!("FAIL  {}: {error}", step.action),
            })
            .collect(),
    }
}

#[test]
fn every_play_passes() {
    let failed = failures(|entry| entry, failed_steps);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// As the workshop's direction setting shows every preview, whatever the preview asks for.
#[test]
fn every_play_passes_right_to_left() {
    let failed = failures(|entry| entry.dir(Direction::Rtl), failed_steps);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn no_preview_breaks_an_accessibility_rule_that_is_an_error() {
    let broken = failures(
        |entry| entry,
        |play| {
            play.check_a11y()
                .at_least(Severity::Error)
                .map(ToString::to_string)
                .collect()
        },
    );
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
