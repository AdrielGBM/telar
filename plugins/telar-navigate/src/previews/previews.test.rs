use std::collections::HashSet;

use telar::preview::a11y::Severity;
use telar::preview::{Play, PreviewEntry};

use crate::telar_all_previews as previews;

fn mount(entry: &PreviewEntry) -> Play {
    Play::mount(&entry.locale(const { &telar::locale_tag!("en") }))
        .unwrap_or_else(|error| panic!("`{}` does not mount: {error}", entry.id))
}

#[test]
fn every_preview_has_its_own_id() {
    let entries = previews();
    let ids: HashSet<&str> = entries.iter().map(|entry| entry.id).collect();
    assert_eq!(ids.len(), entries.len());
}

#[test]
fn every_preview_mounts_and_breaks_no_accessibility_rule_that_is_an_error() {
    for entry in previews() {
        let report = mount(&entry).check_a11y();
        assert_eq!(
            report.at_least(Severity::Error).count(),
            0,
            "`{}`:\n{report}",
            entry.id
        );
    }
}

#[test]
fn every_play_passes() {
    for entry in previews() {
        let mut play = mount(&entry);
        if let Err(error) = play.run() {
            panic!("`{}`: {error}", entry.id);
        }
    }
}
