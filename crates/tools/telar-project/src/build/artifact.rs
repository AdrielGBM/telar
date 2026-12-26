//! The pre-transpiled build artifact: what `cargo telar transpile` leaves behind, and how the macro decides whether it still answers for the `.rsx` on disk.
//!
//! Same split as the baked asset artifact next door — an index the macro reads, beside generated Rust nobody parses. It is a *second* copy of a question the macro can also answer itself, so the only thing that matters here is being sure: an index that claims more than it can back makes the build compile last week's markup and say nothing. Hence a hash per source rather than a timestamp, and a set comparison rather than a count.
//!
//! The index sits beside its directory ([`super::BuildFlavor::index_filename`]) rather than inside it, because [`crate::prune_stale_generated`] sweeps that directory and the artifact has to survive a sweep that finds no live output at all.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::BuildFlavor;
use crate::PreludeEntry;

/// Bumped whenever the generated Rust changes shape in a way an older `telar-macros` cannot wire — an output path convention, a preview const's name or module, how a baked asset is read, how a component takes its props and children, how a loop hands each row its item. Any mismatch is refused with the command that rewrites it, as an artifact that no longer answers for its sources is.
pub const BUILD_ARTIFACT_FORMAT: u32 = 45;

/// One `.rsx` the artifact was written from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildEntry {
    /// Path to the `.rsx`, relative to the package's `src/`, with `/` separators so an artifact written on one platform reads on another.
    pub source: String,
    /// Content hash of that `.rsx` at transpile time — how a source edited since is detected.
    pub hash: String,
    /// Content hash of the generated Rust this produced. The editor mirrors an *unsaved* buffer into the same directory, so a source hash alone would let the build compile what the editor is showing rather than what is on disk — which is the one thing an artifact must never do quietly.
    pub output_hash: String,
    /// Whether the file declared any `[preview]`, which is the only thing about its *content* the wiring needs to know.
    pub previews: bool,
    /// The bytes of that `.rsx` where its markup names a handle bare, with no `$`: what telling from any other name takes a transpiler, baked for a build that shows its own source and has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handles: Vec<Range<usize>>,
}

/// The index `.telar/build.json` (or `build-hot.json`) holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildIndex {
    /// [`BUILD_ARTIFACT_FORMAT`] at the time this was written.
    pub format: u32,
    /// What produced this file, for diagnostics — e.g. `"cargo-telar 0.1.8"`.
    pub producer: String,
    /// The `telar` version the generated Rust was written against, compared the same way and for the same reason as the asset artifact's.
    pub telar_version: String,
    /// The theme type the sources were transpiled against. A build naming a different one gets different Rust for the same markup, so it cannot use this.
    pub theme: Option<String>,
    /// The `[telar] prelude` the sources were transpiled against, as each glob's path. A different one imports a different set of crates into the same markup, so a build declaring another cannot use this. Absent in an index written before the key existed, which is the empty prelude every such transpile used.
    #[serde(default)]
    pub prelude: Vec<String>,
    /// Whether any generated file reaches into the baked asset module. Wiring that module is the reader's decision, not this one's, and it declines when the asset artifact is unusable — so output that references it has to be re-produced instead, or the reference resolves to nothing and rustc reports it against generated code rather than against the `.rsx` line that named the asset.
    pub uses_assets: bool,
    /// One entry per `.rsx` the transpile covered.
    pub entries: Vec<BuildEntry>,
}

impl BuildIndex {
    /// The index as pretty-printed JSON, the form `.telar/build.json` holds.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("BuildIndex holds only strings, bools and a Vec")
    }

    /// Whether this artifact can be wired as-is for the `.rsx` currently under `src_dir`.
    ///
    /// Every source has to be listed and unchanged, every listed source has to still be there, and the Rust each one names has to still be on disk: a file added since the transpile has no generated Rust to wire, one deleted since would be wired to output that is about to be pruned, and output deleted by hand would be wired to nothing at all — which rustc reports against a file nobody wrote.
    ///
    /// Reading the sources to hash them is the cost of being sure, and it is the same read the macro does anyway to emit its rerun triggers.
    pub fn answers_for(
        &self,
        src_dir: &Path,
        generated_dir: &Path,
        theme: Option<&str>,
        prelude: &[PreludeEntry],
        current_telar_version: &str,
    ) -> bool {
        if self.format != BUILD_ARTIFACT_FORMAT
            || self.telar_version != current_telar_version
            || self.theme.as_deref() != theme
            || !self.was_transpiled_with(prelude)
        {
            return false;
        }
        let listed: HashMap<&str, &BuildEntry> = self
            .entries
            .iter()
            .map(|entry| (entry.source.as_str(), entry))
            .collect();
        let sources = crate::find_rsx_files(src_dir);
        if sources.len() != listed.len() {
            return false;
        }
        sources.iter().all(|path| {
            let Some(relative) = crate::relative_slashed(path, src_dir) else {
                return false;
            };
            let Some(entry) = listed.get(relative.as_str()) else {
                return false;
            };
            let output_matches = crate::relative_output_path(path, src_dir)
                .and_then(|rel| std::fs::read(generated_dir.join(rel)).ok())
                .is_some_and(|bytes| crate::content_hash(&bytes) == entry.output_hash);
            output_matches
                && std::fs::read(path)
                    .map(|bytes| crate::content_hash(&bytes) == entry.hash)
                    .unwrap_or(false)
        })
    }

    /// Whether the sources were transpiled against exactly `prelude`, in the same order.
    pub fn was_transpiled_with(&self, prelude: &[PreludeEntry]) -> bool {
        self.prelude
            .iter()
            .map(String::as_str)
            .eq(prelude.iter().map(PreludeEntry::path))
    }

    /// The entry for a `.rsx`, by its path under `src_dir`.
    pub fn entry_for(&self, rsx_path: &Path, src_dir: &Path) -> Option<&BuildEntry> {
        let relative = crate::relative_slashed(rsx_path, src_dir)?;
        self.entries.iter().find(|entry| entry.source == relative)
    }
}

/// Reads `<package_dir>/.telar/<flavor>.json`, or `None` when nothing has transpiled this package yet.
///
/// A malformed index reads as absent rather than as an error: the reader's answer to both is to transpile for itself, and a corrupt artifact is not something the person compiling can act on.
pub fn read_build_index(package_dir: &Path, flavor: BuildFlavor) -> Option<BuildIndex> {
    let path = index_path(package_dir, flavor);
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

/// Writes the index beside the flavor's generated directory.
pub fn write_build_index(
    package_dir: &Path,
    flavor: BuildFlavor,
    index: &BuildIndex,
) -> std::io::Result<()> {
    let path = index_path(package_dir, flavor);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::write_if_changed_atomic(&path, &format!("{}\n", index.to_json()))
}

/// Why the last `cargo telar transpile` produced nothing for a flavor, left where the macro can read it.
///
/// The macro carries no transpiler, so when the index no longer answers it can only say that, not why. Without this record the reason would live only in the CLI's stderr, and a build started any other way (a plain `cargo build`, the editor's own check) would be told to re-run a command that fails again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildFailure {
    /// One entry per file refused, in the order the sources are walked.
    pub refused: Vec<Refusal>,
}

/// One file a transpile refused, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// The `.rsx` this was recorded against, or `None` when it belongs to no source a path under `src/` can name, so no edit can be seen to have fixed it.
    pub source: Option<FailedSource>,
    /// The error exactly as the compiler would print it, location included.
    pub message: String,
}

/// The `.rsx` a [`Refusal`] was recorded against, as it was when it failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedSource {
    /// Relative to the package's `src/`, with `/` separators.
    pub path: String,
    /// Content hash of the file when it failed, or `None` when it could not be read. How a failure the author has since fixed is told apart from one still standing.
    pub hash: Option<String>,
}

impl BuildFailure {
    /// The refusals whose source has not changed since, which are what a build would still hit.
    pub fn standing(&self, src_dir: &Path) -> Vec<&Refusal> {
        self.refused
            .iter()
            .filter(|refusal| refusal.still_applies(src_dir))
            .collect()
    }
}

impl Refusal {
    /// Whether the source this was recorded against is still byte-identical, so the message still describes what the build would hit.
    fn still_applies(&self, src_dir: &Path) -> bool {
        let Some(source) = &self.source else {
            return true;
        };
        let current = std::fs::read(src_dir.join(&source.path))
            .ok()
            .map(|bytes| crate::content_hash(&bytes));
        current == source.hash
    }
}

/// The line a report of refused files ends with.
pub fn refused_count(files: usize) -> String {
    match files {
        1 => "1 `.rsx` file could not be transpiled".to_string(),
        _ => format!("{files} `.rsx` files could not be transpiled"),
    }
}

/// Reads the failure left beside the flavor's index, or `None` when the last transpile succeeded or none ran.
pub fn read_build_failure(package_dir: &Path, flavor: BuildFlavor) -> Option<BuildFailure> {
    let content = std::fs::read_to_string(failure_path(package_dir, flavor)).ok()?;
    serde_json::from_str(&content).ok()
}

/// Records why the last transpile of `flavor` failed, beside the index it could not write.
pub fn write_build_failure(
    package_dir: &Path,
    flavor: BuildFlavor,
    failure: &BuildFailure,
) -> std::io::Result<()> {
    let path = failure_path(package_dir, flavor);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(failure).expect("a BuildFailure holds only text");
    crate::write_if_changed_atomic(&path, &format!("{json}\n"))
}

/// Forgets a recorded failure; a success has to, or the macro would keep reporting an error that is gone.
pub fn clear_build_failure(package_dir: &Path, flavor: BuildFlavor) {
    let _ = std::fs::remove_file(failure_path(package_dir, flavor));
}

fn failure_path(package_dir: &Path, flavor: BuildFlavor) -> std::path::PathBuf {
    package_dir.join(".telar").join(flavor.failure_filename())
}

fn index_path(package_dir: &Path, flavor: BuildFlavor) -> std::path::PathBuf {
    package_dir.join(".telar").join(flavor.index_filename())
}
