//! Where a scaffolded project takes telar from: the registry, or a checkout on this machine.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf, Prefix};

use telar_project::{
    ArtifactWriter, CargoManifest, DEVTOOLS_PACKAGE, ResolvedTelar, Tool, WORKSHOP_PACKAGE,
};

/// A telar crate a scaffolded manifest depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TelarPackage {
    Telar,
    Components,
    Devtools,
    Workshop,
}

impl TelarPackage {
    pub(super) const ALL: [Self; 4] = [
        Self::Telar,
        Self::Components,
        Self::Devtools,
        Self::Workshop,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Telar => "telar",
            Self::Components => "telar-components",
            Self::Devtools => DEVTOOLS_PACKAGE,
            Self::Workshop => WORKSHOP_PACKAGE,
        }
    }
}

#[derive(Debug)]
pub(super) enum TelarSource {
    /// The release this binary belongs to.
    Registry,
    Checkout {
        /// Who writes the project's artifacts for the checkout's `telar`.
        writer: ArtifactWriter,
        /// Each package's directory, relative to the project's and `/`-separated.
        paths: BTreeMap<TelarPackage, String>,
    },
}

impl TelarSource {
    /// The registry, or the checkout at `checkout` as a project at `project`, which need not exist yet, reaches it.
    pub(super) fn new(checkout: Option<&Path>, project: &Path) -> Result<Self, String> {
        match checkout {
            None => Ok(Self::Registry),
            Some(checkout) => Self::checkout(checkout, project),
        }
    }

    fn checkout(checkout: &Path, project: &Path) -> Result<Self, String> {
        let refused = |why: String| {
            format!(
                "`{}` is not a checkout of telar: {why}. Pass the root of the repository, where its workspace's Cargo.toml is",
                checkout.display()
            )
        };
        let root = checkout
            .canonicalize()
            .map_err(|error| refused(error.to_string()))?;
        let workspace = CargoManifest::read(&root)
            .filter(CargoManifest::is_workspace)
            .ok_or_else(|| refused("it has no Cargo.toml with a `[workspace]`".to_string()))?;
        let members: Vec<(PathBuf, CargoManifest)> = telar_project::workspace_member_dirs(&root)
            .into_iter()
            .filter_map(|dir| CargoManifest::read(&dir).map(|manifest| (dir, manifest)))
            .collect();
        let project = resolved(project);
        let mut paths = BTreeMap::new();
        let mut telar = None;
        for package in TelarPackage::ALL {
            let (dir, manifest) = members
                .iter()
                .find(|(_, manifest)| manifest.package_name() == Some(package.name()))
                .ok_or_else(|| {
                    refused(format!(
                        "no member of its workspace is called `{}`",
                        package.name()
                    ))
                })?;
            if package == TelarPackage::Telar {
                telar = version_of(manifest, &workspace)
                    .map(|version| ResolvedTelar::at(dir, manifest, version));
            }
            paths.insert(package, relative(dir, &project));
        }
        let telar = telar.ok_or_else(|| refused("its `telar` declares no version".to_string()))?;
        let writer = ArtifactWriter::new(telar_baker::producer(Tool::Cli), &telar)
            .map_err(|foreign| super::sources::foreign_telar(&foreign))?;
        Ok(Self::Checkout { writer, paths })
    }

    /// Who transpiles the project for the telar it resolves.
    pub(super) fn writer(&self) -> ArtifactWriter {
        match self {
            Self::Registry => ArtifactWriter::for_this_build(
                telar_baker::producer(Tool::Cli),
                env!("CARGO_PKG_VERSION"),
            ),
            Self::Checkout { writer, .. } => writer.clone(),
        }
    }

    /// The telar the project resolves.
    pub(super) fn version(&self) -> &str {
        match self {
            Self::Registry => env!("CARGO_PKG_VERSION"),
            Self::Checkout { writer, .. } => writer.telar_version(),
        }
    }

    /// The keys of an application's dependency on `package` that say where it comes from. A checkout's version is left out, so the project keeps building as the checkout moves on.
    pub(super) fn requirement(&self, package: TelarPackage) -> String {
        match self {
            Self::Registry => format!("version = \"{}\"", self.version()),
            Self::Checkout { paths, .. } => path_key(&paths[&package]),
        }
    }

    /// The same for a library, which is pinned to one telar wherever it comes from: cargo drops the path from what it publishes and keeps the version.
    pub(super) fn pinned(&self, package: TelarPackage) -> String {
        let version = format!("version = \"={}\"", self.version());
        match self {
            Self::Registry => version,
            Self::Checkout { paths, .. } => format!("{version}, {}", path_key(&paths[&package])),
        }
    }
}

fn path_key(path: &str) -> String {
    format!("path = {}", toml::Value::String(path.to_string()))
}

fn version_of(telar: &CargoManifest, workspace: &CargoManifest) -> Option<String> {
    let own = telar.table().get("package")?.get("version")?;
    own.as_str()
        .or_else(|| {
            workspace
                .table()
                .get("workspace")?
                .get("package")?
                .get("version")?
                .as_str()
        })
        .map(str::to_string)
}

/// `path` with its symbolic links followed as far as it exists.
fn resolved(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    absolute
        .ancestors()
        .find_map(|ancestor| {
            let rest = absolute.strip_prefix(ancestor).ok()?;
            Some(ancestor.canonicalize().ok()?.join(rest))
        })
        .unwrap_or(absolute)
}

/// `dir` as a manifest in `from` names it, as `cargo add --path` writes one; the absolute path when the two share no root, as on two drives.
fn relative(dir: &Path, from: &Path) -> String {
    let shared = dir
        .components()
        .zip(from.components())
        .take_while(|(a, b)| a == b)
        .count();
    if shared == 0 {
        return absolute(dir);
    }
    let up = from.components().skip(shared).map(|_| "..".to_string());
    let down = dir
        .components()
        .skip(shared)
        .map(|part: Component<'_>| part.as_os_str().to_string_lossy().into_owned());
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// `dir`, an absolute path, `/`-separated and with the drive or the share it is on spelled as people write it, not in the `\\?\` form Windows resolves a path to.
fn absolute(dir: &Path) -> String {
    let mut spelled = String::new();
    for part in dir.components() {
        match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    spelled.push(char::from(letter));
                    spelled.push(':');
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    spelled.push_str("//");
                    spelled.push_str(&server.to_string_lossy());
                    spelled.push('/');
                    spelled.push_str(&share.to_string_lossy());
                }
                _ => return dir.display().to_string(),
            },
            Component::RootDir => spelled.push('/'),
            other => {
                if !spelled.ends_with('/') {
                    spelled.push('/');
                }
                spelled.push_str(&other.as_os_str().to_string_lossy());
            }
        }
    }
    spelled
}

#[cfg(test)]
#[path = "telar_source.test.rs"]
mod tests;
