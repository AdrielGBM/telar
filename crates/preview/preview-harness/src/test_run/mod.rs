//! The run itself, the options it reads and what it reports.
//!
//! What a run found is read on every target, so a review panel reads `report.json` wherever it runs.

mod options;
mod report;
mod run;
mod snapshot_check;

#[cfg(feature = "snapshots")]
#[path = "snapshots.rs"]
mod snapshots;
#[cfg(not(feature = "snapshots"))]
#[path = "no_snapshots.rs"]
mod snapshots;

use std::path::Path;

pub use options::{OptionsError, PreviewFilter, SnapshotSetting, TestOptions};
pub use report::{
    A11yCheck, A11yFinding, BuildCheck, CellReport, CheckStatus, PlayCheck, PlayStepReport,
    PreviewReport, SnapshotCheck, TeardownCheck, TestReport, TestRun, TestSummary,
};
pub use run::Runner;

/// `path` relative to the directory the run was started from, where it is inside it: what a person reads in a terminal and a CI log.
fn shown(path: &Path) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok().map(Path::to_path_buf))
        .unwrap_or_else(|| path.to_path_buf())
        .display()
        .to_string()
}
