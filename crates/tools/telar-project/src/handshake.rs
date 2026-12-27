//! What a tool and a `telar` have to agree on before one writes a package's `.telar/` and the other reads it: the formats of the artifacts, checked before anything is written, and what each artifact's index says of itself, checked before anything is read.
//!
//! Both sides are needed. Projects that take one library by path share its `.telar/`, so the last tool to run decides what all of them read: a tool the project's `telar` cannot read has to stop before it writes, and a build that finds what such a tool left has to say so rather than blame the sources.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The format of each artifact under `.telar/`, by the artifact's name.
///
/// A `telar` declares the ones it reads in its `Cargo.toml`, as `[package.metadata.telar.artifact-formats]`, which cargo carries into the published crate and answers in `cargo metadata`, so a tool learns them without building it. Names are open because another version may have an artifact this one does not, which is a difference like any other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArtifactFormats(BTreeMap<String, u32>);

impl ArtifactFormats {
    /// The formats this build writes and reads.
    pub fn current() -> Self {
        let formats = [
            ("assets", crate::ASSET_ARTIFACT_FORMAT),
            ("build", crate::BUILD_ARTIFACT_FORMAT),
            ("catalog", crate::CATALOG_ARTIFACT_FORMAT),
        ];
        Self(
            formats
                .into_iter()
                .map(|(artifact, format)| (artifact.to_string(), format))
                .collect(),
        )
    }

    /// What `metadata`, the `[package.metadata]` of a `telar`, declares, or `None` for one from before it declared any.
    fn declared_in<T: Serialize>(metadata: &T) -> Option<Self> {
        let metadata = serde_json::to_value(metadata).ok()?;
        serde_json::from_value(metadata["telar"]["artifact-formats"].clone()).ok()
    }
}

impl std::fmt::Display for ArtifactFormats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (at, (artifact, format)) in self.0.iter().enumerate() {
            if at > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{artifact} {format}")?;
        }
        Ok(())
    }
}

/// The `telar` a project builds with, as cargo resolved it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTelar {
    /// Its version, which every artifact written for it records.
    pub version: String,
    /// The directory of its `Cargo.toml`.
    pub dir: PathBuf,
    /// The formats it declares it reads, or `None` for one from before it declared any, whose formats are all older than this build's.
    pub formats: Option<ArtifactFormats>,
}

impl ResolvedTelar {
    /// The `telar` the workspace at `workspace_root` resolves, or `None` when cargo cannot be run or names none.
    ///
    /// The one an artifact has to be written against, never the producing tool's own: a project can pin another `telar` than the tool belongs to. It runs the full resolve, since `--no-deps` names `telar` only where it is a workspace member.
    pub fn resolve(workspace_root: &Path) -> Option<Self> {
        let metadata = crate::cargo_metadata(workspace_root, crate::ResolvedFeatures::Default)?;
        Self::in_metadata(&metadata)
    }

    /// The `telar` that `metadata`, the output of [`cargo_metadata`](crate::cargo_metadata), resolves.
    pub fn in_metadata(metadata: &serde_json::Value) -> Option<Self> {
        let package = metadata["packages"]
            .as_array()?
            .iter()
            .find(|package| package["name"] == "telar")?;
        Some(Self {
            version: package["version"].as_str()?.to_string(),
            dir: Path::new(package["manifest_path"].as_str()?)
                .parent()?
                .to_path_buf(),
            formats: ArtifactFormats::declared_in(&package["metadata"]),
        })
    }

    /// The `telar` of `version` whose `Cargo.toml` is `manifest`, in `dir`, for a project cargo cannot resolve yet.
    pub fn at(dir: &Path, manifest: &crate::CargoManifest, version: String) -> Self {
        let metadata = manifest
            .table()
            .get("package")
            .and_then(|package| package.get("metadata"));
        Self {
            version,
            dir: dir.to_path_buf(),
            formats: metadata.and_then(ArtifactFormats::declared_in),
        }
    }
}

/// The right to write a package's `.telar/`, held by a tool whose formats the `telar` that will read it reads.
///
/// Everything that writes an artifact takes one, so nothing can write before the two are compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactWriter {
    producer: String,
    telar_version: String,
}

impl ArtifactWriter {
    /// `producer`, the tool and the build it is, writing for `telar`, refused when that `telar` declares other formats than this build's, or none.
    pub fn new(
        producer: impl Into<String>,
        telar: &ResolvedTelar,
    ) -> Result<Self, Box<ForeignTelar>> {
        let producer = producer.into();
        match telar.formats == Some(ArtifactFormats::current()) {
            true => Ok(Self::for_this_build(producer, &telar.version)),
            false => Err(Box::new(ForeignTelar {
                producer,
                telar: telar.clone(),
            })),
        }
    }

    /// `producer` writing for a `telar` of `telar_version` known to be of this build, or that cargo cannot name, whose build is about to say why.
    pub fn for_this_build(producer: impl Into<String>, telar_version: &str) -> Self {
        Self {
            producer: producer.into(),
            telar_version: telar_version.to_string(),
        }
    }

    /// What an index names as its writer.
    pub fn producer(&self) -> &str {
        &self.producer
    }

    /// The version of the `telar` this writes for, which an index records.
    pub fn telar_version(&self) -> &str {
        &self.telar_version
    }
}

/// A project whose `telar` does not read what this build writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignTelar {
    /// The tool that would have written, and the build it is.
    pub producer: String,
    /// The `telar` the project builds with.
    pub telar: ResolvedTelar,
}

impl ForeignTelar {
    /// The command that installs the build of `tool` this project's `telar` reads.
    pub fn install_command(&self, tool: Tool) -> String {
        tool.install_command(&self.telar.dir, &self.telar.version)
    }
}

impl std::fmt::Display for ForeignTelar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { producer, telar } = self;
        write!(
            f,
            "{producer} cannot write for this project's telar: it writes `.telar/` in the formats {}, and telar {}, at {}, ",
            ArtifactFormats::current(),
            telar.version,
            telar.dir.display()
        )?;
        match &telar.formats {
            Some(formats) => write!(f, "reads {formats}"),
            None => f.write_str("is from before a telar declared the ones it reads"),
        }
    }
}

impl std::error::Error for ForeignTelar {}

/// A program of telar's that writes a package's `.telar/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// `cargo-telar`, which writes all of it.
    Cli,
    /// `telar-analyzer`, which bakes what a buffer names before any build has.
    Analyzer,
}

impl Tool {
    /// The package it is installed from, which is also what its binary is called.
    pub fn package(self) -> &'static str {
        match self {
            Self::Cli => "cargo-telar",
            Self::Analyzer => "telar-analyzer",
        }
    }

    /// The command that installs the build of it that goes with the telar whose crates `dir` is or stands among: from its checkout where there is one, from the registry at `version` otherwise.
    pub fn install_command(self, dir: &Path, version: &str) -> String {
        let member = Path::new("crates/tools").join(self.package());
        let checkout = crate::find_ancestor_dir(dir, |above| {
            above.join(&member).join("Cargo.toml").is_file()
        });
        match checkout {
            Some(root) => format!("cargo install --path {}", root.join(member).display()),
            None => format!("cargo install {} --version {version}", self.package()),
        }
    }

    /// [`install_command`](Self::install_command) for the telar this crate was compiled from, which is the one reading.
    pub fn install_own_command(self, version: &str) -> String {
        self.install_command(Path::new(env!("CARGO_MANIFEST_DIR")), version)
    }
}

/// Why an artifact's index says nothing this build can use, whatever the sources are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    /// The file is there and cannot be read, or is not an index.
    Unreadable(String),
    /// Another build of a tool wrote it, in a format this one does not read. Checked before the version, which a format this build does not know promises nothing about.
    Format {
        /// The format it is in.
        found: u32,
        /// The format this build reads.
        expected: u32,
        /// What wrote it.
        producer: String,
    },
    /// It was written for another `telar`, whose functions the generated Rust calls.
    TelarVersion {
        /// The version it was written for.
        found: String,
        /// The version of this build.
        expected: String,
        /// What wrote it.
        producer: String,
    },
}

impl std::fmt::Display for Unusable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(error) => write!(f, "it could not be read: {error}"),
            Self::Format {
                found,
                expected,
                producer,
            } => write!(
                f,
                "{producer} wrote it in format {found}, and this build of telar reads format {expected}"
            ),
            Self::TelarVersion {
                found,
                expected,
                producer,
            } => write!(
                f,
                "{producer} wrote it for telar {found}, and this build uses telar {expected}"
            ),
        }
    }
}

impl Unusable {
    /// The command that replaces a baked artifact this is said of, for a build of telar `version`.
    pub(crate) fn bake_command(&self, version: &str) -> String {
        match self {
            Self::Format { .. } => format!(
                "{} && cargo telar bake",
                Tool::Cli.install_own_command(version)
            ),
            Self::Unreadable(_) | Self::TelarVersion { .. } => {
                "cargo telar bake (or build through cargo telar check/dev/build, which bake first)"
                    .to_string()
            }
        }
    }
}

/// What every index says of itself, in every format: read alone first, so one whose shape has changed since still says who wrote it.
#[derive(Deserialize)]
struct Header {
    format: u32,
    producer: String,
    telar_version: String,
}

/// The index at `path`, when it is in `format` and written for `telar_version`. `Ok(None)` when there is no file.
pub(crate) fn read_current_index<T: DeserializeOwned>(
    path: &Path,
    format: u32,
    telar_version: &str,
) -> Result<Option<T>, Unusable> {
    let unreadable = |error: String| Unusable::Unreadable(error);
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(e.to_string())),
    };
    let header: Header = serde_json::from_str(&text).map_err(|e| unreadable(e.to_string()))?;
    if header.format != format {
        return Err(Unusable::Format {
            found: header.format,
            expected: format,
            producer: header.producer,
        });
    }
    if header.telar_version != telar_version {
        return Err(Unusable::TelarVersion {
            found: header.telar_version,
            expected: telar_version.to_string(),
            producer: header.producer,
        });
    }
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| unreadable(e.to_string()))
}

/// Writes the index `json` at `path` and says whether it did: an index that differs from the one there by its producer alone is left as it is.
///
/// Every commit of a tool is another producer, and a build that reads an index runs again when it changes.
pub fn write_index(path: &Path, json: &str) -> std::io::Result<bool> {
    let written = std::fs::read_to_string(path).ok();
    if written.is_some_and(|written| {
        without_producer(&written).is_some_and(|written| Some(written) == without_producer(json))
    }) {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::write_if_changed_atomic(path, &format!("{json}\n"))?;
    Ok(true)
}

fn without_producer(json: &str) -> Option<serde_json::Value> {
    let mut index: serde_json::Value = serde_json::from_str(json).ok()?;
    index.as_object_mut()?.remove("producer");
    Some(index)
}

#[cfg(test)]
#[path = "handshake.test.rs"]
mod tests;
