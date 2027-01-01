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
use crate::{ArtifactWriter, AssetContext, PreludeEntry, Unusable, UnusableAssets};

/// Bumped whenever the generated Rust changes shape in a way an older `telar-macros` cannot wire — an output path convention, a preview const's name or module, how a baked asset is read, how a component takes its props and children, how a loop hands each row its item. Any mismatch is refused, by a tool before it writes and by the macro before it wires. The `Cargo.toml` of `telar` declares it too, which is where a tool reads it.
pub const BUILD_ARTIFACT_FORMAT: u32 = 50;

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
    /// What last changed this file, the tool and the build it is — e.g. `"cargo-telar 0.2.4 (9b33dcfa4)"`.
    pub producer: String,
    /// The `telar` version the generated Rust was written against, compared the same way and for the same reason as the asset artifact's.
    pub telar_version: String,
    /// The theme type the sources were transpiled against. A build naming a different one gets different Rust for the same markup, so it cannot use this.
    pub theme: Option<String>,
    /// The `[telar] prelude` the sources were transpiled against, as each glob's path. A different one imports a different set of crates into the same markup, so a build declaring another cannot use this.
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

    /// The index of the package, when what it describes can be wired as-is for the `.rsx` on disk now, and otherwise the first reason it cannot.
    ///
    /// Every source has to be listed and unchanged, every listed source has to still be there, and the Rust each one names has to still be on disk: a file added since the transpile has no generated Rust to wire, one deleted since would be wired to output that is about to be pruned, and output deleted by hand would be wired to nothing at all — which rustc reports against a file nobody wrote.
    ///
    /// Reading the sources to hash them is the cost of being sure, and it is the same read the macro does anyway to emit its rerun triggers.
    pub fn for_build(request: &BuildRequest<'_>) -> Result<Self, StaleBuild> {
        let index = check_build_index(request.package_dir, request.flavor, request.telar_version)
            .map_err(StaleBuild::Unusable)?
            .ok_or(StaleBuild::Missing)?;
        match index.stale_for(request) {
            Some(stale) => Err(stale),
            None => Ok(index),
        }
    }

    fn stale_for(&self, request: &BuildRequest<'_>) -> Option<StaleBuild> {
        if self.theme.as_deref() != request.theme {
            return Some(StaleBuild::Theme {
                found: self.theme.clone(),
                expected: request.theme.map(str::to_string),
            });
        }
        let declared = request.prelude.iter().map(PreludeEntry::path);
        if !self.prelude.iter().map(String::as_str).eq(declared.clone()) {
            return Some(StaleBuild::Prelude {
                found: self.prelude.clone(),
                expected: declared.map(str::to_string).collect(),
            });
        }
        let src_dir = request.package_dir.join("src");
        let generated_dir = super::generated_dir(request.package_dir, request.flavor);
        let mut unseen: HashMap<&str, &BuildEntry> = self
            .entries
            .iter()
            .map(|entry| (entry.source.as_str(), entry))
            .collect();
        for path in crate::find_rsx_files(&src_dir) {
            let shown = || slashed(&path, &src_dir);
            let entry = crate::relative_slashed(&path, &src_dir)
                .and_then(|relative| unseen.remove(relative.as_str()));
            let Some((entry, output)) = entry.zip(crate::relative_output_path(&path, &src_dir))
            else {
                return Some(StaleBuild::SourceAdded(shown()));
            };
            if !has_hash(&path, &entry.hash) {
                return Some(StaleBuild::SourceEdited(shown()));
            }
            let output_file = generated_dir.join(&output);
            if !has_hash(&output_file, &entry.output_hash) {
                let output = format!(
                    "{}/{}",
                    request.flavor.dir_name(),
                    slashed(&output_file, &generated_dir)
                );
                return Some(match output_file.is_file() {
                    true => StaleBuild::OutputEdited(output),
                    false => StaleBuild::OutputMissing(output),
                });
            }
        }
        if let Some(removed) = unseen.into_keys().min() {
            return Some(StaleBuild::SourceRemoved(removed.to_string()));
        }
        // Output that reaches into the baked asset module is only wirable while that module is: declared against an unusable artifact it would resolve to nothing, and rustc would report it against generated code instead of the `.rsx` line that named the asset.
        self.uses_assets
            .then(|| request.assets.unusable())
            .flatten()
            .map(StaleBuild::Assets)
    }

    /// The entry for a `.rsx`, by its path under `src_dir`.
    pub fn entry_for(&self, rsx_path: &Path, src_dir: &Path) -> Option<&BuildEntry> {
        let relative = crate::relative_slashed(rsx_path, src_dir)?;
        self.entries.iter().find(|entry| entry.source == relative)
    }
}

/// `path` as a message names it: under `base` where it can be, as it is where it cannot.
fn slashed(path: &Path, base: &Path) -> String {
    crate::relative_slashed(path, base).unwrap_or_else(|| path.display().to_string())
}

fn has_hash(path: &Path, hash: &str) -> bool {
    std::fs::read(path).is_ok_and(|bytes| crate::content_hash(&bytes) == hash)
}

/// What a build compiling a package asks of its artifact.
#[derive(Clone, Copy)]
pub struct BuildRequest<'a> {
    /// The package's directory.
    pub package_dir: &'a Path,
    /// The shape the build compiles.
    pub flavor: BuildFlavor,
    /// The theme type the build names.
    pub theme: Option<&'a str>,
    /// The `[telar] prelude` the package declares.
    pub prelude: &'a [PreludeEntry],
    /// The `telar` the build uses.
    pub telar_version: &'a str,
    /// The package's baked assets.
    pub assets: &'a AssetContext,
}

/// Why a package's transpiled `.rsx` cannot be compiled as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaleBuild {
    /// Nothing has transpiled the package.
    Missing,
    /// Whatever the sources are, this build cannot use what was written.
    Unusable(Unusable),
    /// It was transpiled against another theme type, which is other Rust for the same markup.
    Theme {
        /// The one it was transpiled against.
        found: Option<String>,
        /// The one the build names.
        expected: Option<String>,
    },
    /// It was transpiled under another `[telar] prelude`, whose crates the generated Rust imports, in that order.
    Prelude {
        /// The one it was transpiled under, as each glob's path.
        found: Vec<String>,
        /// The one the package declares.
        expected: Vec<String>,
    },
    /// This `.rsx`, under `src/`, has no Rust.
    SourceAdded(String),
    /// This `.rsx`, under `src/`, is gone and its Rust is not.
    SourceRemoved(String),
    /// This `.rsx`, under `src/`, is not the one its Rust came from.
    SourceEdited(String),
    /// This generated file, under `.telar/`, is gone.
    OutputMissing(String),
    /// This generated file, under `.telar/`, is not what the transpile wrote.
    OutputEdited(String),
    /// The generated Rust draws baked assets that cannot be wired.
    Assets(UnusableAssets),
}

impl StaleBuild {
    /// Whether another build of a tool wrote what is on disk, so running the same one again changes nothing.
    pub fn is_foreign(&self) -> bool {
        matches!(
            self,
            Self::Unusable(Unusable::Format { .. })
                | Self::Assets(UnusableAssets::Unusable(Unusable::Format { .. }))
        )
    }
}

impl std::fmt::Display for StaleBuild {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("there is none"),
            Self::Unusable(why) => why.fmt(f),
            Self::Theme { found, expected } => {
                let named = |theme: &Option<String>| match theme {
                    Some(theme) => format!("the theme `{theme}`"),
                    None => "no theme".to_string(),
                };
                write!(
                    f,
                    "it was transpiled against {}, and this build names {}",
                    named(found),
                    named(expected)
                )
            }
            Self::Prelude { found, expected } => write!(
                f,
                "telar.toml declares `prelude = {expected:?}`, and it was transpiled with `prelude = {found:?}`, so the generated code imports a different set of crates"
            ),
            Self::SourceAdded(source) => write!(f, "`src/{source}` was added since"),
            Self::SourceRemoved(source) => write!(f, "`src/{source}` was removed since"),
            Self::SourceEdited(source) => write!(f, "`src/{source}` was edited since"),
            Self::OutputMissing(output) => {
                write!(f, "`.telar/{output}`, which the transpile wrote, is gone")
            }
            Self::OutputEdited(output) => write!(
                f,
                "`.telar/{output}` is not what the transpile wrote: something else changed it since"
            ),
            Self::Assets(why) => write!(f, "it draws baked assets, and {why}"),
        }
    }
}

/// The index of the package's `flavor` when a build of telar `telar_version` can read it: `Ok(None)` for a package nothing has transpiled, and what is wrong with it otherwise. Whether it still answers for the sources is [`BuildIndex::for_build`]'s.
pub fn check_build_index(
    package_dir: &Path,
    flavor: BuildFlavor,
    telar_version: &str,
) -> Result<Option<BuildIndex>, Unusable> {
    crate::handshake::read_current_index(
        &index_path(package_dir, flavor),
        BUILD_ARTIFACT_FORMAT,
        telar_version,
    )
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
    crate::write_index(&index_path(package_dir, flavor), &index.to_json()).map(|_| ())
}

/// Why the last `cargo telar transpile` produced nothing for a flavor, left where the macro can read it.
///
/// The macro carries no transpiler, so when the index no longer answers it can only say that, not why. Without this record the reason would live only in the CLI's stderr, and a build started any other way (a plain `cargo build`, the editor's own check) would be told to re-run a command that fails again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildFailure {
    /// [`BUILD_ARTIFACT_FORMAT`] of the build that failed: another one's transpiler refuses other markup, so what it says is no news of the sources. Absent in a record written before the key existed.
    #[serde(default)]
    pub format: Option<u32>,
    /// What failed, the tool and the build it is. Absent like `format`.
    #[serde(default)]
    pub producer: Option<String>,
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
    /// Where in the file it stopped, or `None` for a refusal of the file as a whole. Absent in a record written before the key existed.
    #[serde(default)]
    pub broke: Option<BrokenLine>,
}

/// The line of a source a transpile stopped at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokenLine {
    /// 1-based.
    pub line: usize,
    /// What was objected to there, its place left out.
    pub reason: String,
}

impl BuildFailure {
    /// The failure of `writer` over the files `refused` names.
    pub fn new(writer: &ArtifactWriter, refused: Vec<Refusal>) -> Self {
        Self {
            format: Some(BUILD_ARTIFACT_FORMAT),
            producer: Some(writer.producer().to_string()),
            refused,
        }
    }

    /// What recorded this, when it was another build of a tool than the one that goes with this telar.
    pub fn foreign_producer(&self) -> Option<&str> {
        (self.format != Some(BUILD_ARTIFACT_FORMAT))
            .then(|| self.producer.as_deref().unwrap_or("an older cargo-telar"))
    }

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
