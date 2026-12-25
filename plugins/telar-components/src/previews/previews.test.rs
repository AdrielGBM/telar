use std::collections::HashSet;

use telar::preview::host::Args;
use telar::preview::{PreviewContext, PreviewEntry};
use telar::testing::scoped;
use telar::{AvailableSpace, compute_layout};

use crate::telar_all_previews as previews;

fn mount(entry: &PreviewEntry) {
    crate::test_support::fresh_layout_runtime();
    let ctx = PreviewContext::from(Args::for_entry(entry));
    let built = scoped(|| entry.build_root(&ctx));
    let root = built
        .as_ref()
        .unwrap_or_else(|error| panic!("`{}` does not build: {error:?}", entry.id));
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(480.0),
        AvailableSpace::Definite(360.0),
    )
    .unwrap_or_else(|error| panic!("`{}` does not lay out: {error:?}", entry.id));
}

#[test]
fn every_preview_builds_headlessly() {
    for entry in previews() {
        mount(&entry);
    }
}

#[test]
fn every_preview_has_its_own_id() {
    let entries = previews();
    let ids: HashSet<&str> = entries.iter().map(|entry| entry.id).collect();
    assert_eq!(ids.len(), entries.len());
}

/// Built-in tags the catalog previews, which take attributes rather than props.
const BUILT_IN: [&str; 1] = ["image"];

#[test]
fn every_preview_describes_its_component_by_its_props() {
    for entry in previews()
        .into_iter()
        .filter(|entry| !BUILT_IN.contains(&entry.component))
    {
        let schema = entry
            .props
            .unwrap_or_else(|| panic!("`{}` names no props", entry.id))();
        assert!(!schema.fields.is_empty(), "`{}`", entry.id);
    }
}
