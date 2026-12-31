//! The snapshot half of a test run, in a build without `snapshots`: it can take none and write no report.

use std::path::PathBuf;

use crate::snapshot::SnapshotKey;
use crate::{CanvasFrame, DeclaredFaces};

use super::options::TestOptions;
use super::report::{SnapshotCheck, TestRun};

pub(super) enum SnapshotRun {}

pub(super) fn start(_: DeclaredFaces, _: &TestOptions) -> Result<SnapshotRun, String> {
    Err(String::from(
        "this build cannot take snapshots: it was built without telar's `preview-snapshots` feature, which `cargo telar test` turns on",
    ))
}

impl SnapshotRun {
    pub(super) fn check<F: CanvasFrame>(
        &mut self,
        _: &[SnapshotKey],
        _: &F,
        _: Result<&F, &str>,
    ) -> SnapshotCheck {
        match *self {}
    }

    pub(super) fn unbuilt(&mut self, _: &[SnapshotKey], _: &str) {
        match *self {}
    }
}

pub(super) fn write_report(
    _: Option<SnapshotRun>,
    _: &TestRun,
    options: &TestOptions,
) -> Result<Option<PathBuf>, String> {
    match options.target_dir {
        Some(_) => Err(String::from(
            "this build cannot write report.json: it was built without telar's `preview-snapshots` feature, which `cargo telar test` turns on",
        )),
        None => Ok(None),
    }
}
