//! The packages a build route bakes and transpiles before it runs `cargo`: every member of the workspace, and every `[telar] library` it takes by path from outside it.
//!
//! A library taken by path is a checkout someone is working on, so it is prepared like a member: the bake and the transpile say what its artifact should be, and write only what differs. A copy cargo made, from a registry, from git or unpacked from a package, ships its artifact and is never written to.

use std::path::{Path, PathBuf};

use telar_baker::{BakeProblem, DependencyGraph, IconDependency};
use telar_project::{ArtifactWriter, ForeignTelar, ResolvedFeatures, ResolvedTelar, Tool};

use super::config::find_package_dir;

/// What cargo says about the workspace a build runs in.
pub(crate) struct BuildSources {
    pub(super) workspace_root: PathBuf,
    /// Who writes for the `telar` the project resolves, or why this binary must not.
    writer: Result<ArtifactWriter, Box<ForeignTelar>>,
    pub(super) members: Vec<PathBuf>,
    /// Why the crates the workspace is built with could not be read, which leaves `shipped` empty.
    pub(super) graph_problem: Option<BakeProblem>,
    /// The crates each package is built with by default, which are the ones an application ships and credits. `None` when cargo could not say.
    shipped: Option<DependencyGraph>,
    /// The same with every feature on, since the tooling a `dev` or a `preview` adds is optional.
    complete: Option<DependencyGraph>,
    /// The `[telar] library` crates taken by path from outside the workspace, but for those cargo copied.
    libraries: Vec<PathBuf>,
}

impl BuildSources {
    /// The sources of the workspace this process was started in.
    pub(crate) fn here() -> Self {
        let dir = find_package_dir(&[]);
        let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
        Self::of(&root)
    }

    pub(crate) fn of(workspace_root: &Path) -> Self {
        let metadata = telar_project::cargo_metadata(workspace_root, ResolvedFeatures::Default);
        let producer = telar_baker::producer(Tool::Cli);
        let writer = match metadata.as_ref().and_then(ResolvedTelar::in_metadata) {
            Some(telar) => ArtifactWriter::new(producer, &telar),
            None => Ok(ArtifactWriter::for_this_build(
                producer,
                env!("CARGO_PKG_VERSION"),
            )),
        };
        let (shipped, graph_problem) = match metadata
            .as_ref()
            .map(DependencyGraph::from_metadata)
            .transpose()
        {
            Ok(graph) => (graph, None),
            Err(problem) => (None, Some(problem)),
        };
        // Without it, an optional dependency cargo cannot fetch or whose telar.toml is broken is left to the build that turns it on.
        let complete = telar_project::cargo_metadata(workspace_root, ResolvedFeatures::All)
            .and_then(|metadata| DependencyGraph::from_metadata(&metadata).ok());
        let members = telar_project::workspace_member_dirs(workspace_root);
        let libraries = complete
            .as_ref()
            .or(shipped.as_ref())
            .map(|graph| outside(&members, graph.path_libraries()))
            .unwrap_or_default();
        Self {
            workspace_root: workspace_root.to_path_buf(),
            writer,
            members,
            graph_problem,
            shipped,
            complete,
            libraries,
        }
    }

    /// Who writes the artifacts of these packages, or why this process must not: the project's `telar` does not read what this build writes, or this executable was rebuilt since it started.
    ///
    /// A bake and a transpile each take the writer, so neither can write before it is asked for.
    pub(crate) fn writer(&self) -> Result<&ArtifactWriter, String> {
        if let Some(reason) = super::transpile::outdated() {
            return Err(reason);
        }
        self.writer
            .as_ref()
            .map_err(|foreign| foreign_telar(foreign))
    }

    /// Every package a bake and a transpile write and an edit to which changes what the build compiles, each after the ones it is built with.
    pub(crate) fn packages(&self) -> Vec<PathBuf> {
        let packages = self
            .members
            .iter()
            .chain(&self.libraries)
            .cloned()
            .collect();
        match self.complete.as_ref().or(self.shipped.as_ref()) {
            Some(graph) => graph.bake_order(packages),
            None => packages,
        }
    }

    /// Every crate `package` is built with that can carry baked icons, or `None` when cargo could not say.
    pub(super) fn icon_dependencies(&self, package: &Path) -> Option<Vec<IconDependency>> {
        [&self.shipped, &self.complete]
            .into_iter()
            .flatten()
            .find_map(|graph| graph.icon_dependencies(package))
    }
}

/// What stops a command that would write for a `telar` that does not read it, and what to run instead.
pub(super) fn foreign_telar(foreign: &ForeignTelar) -> String {
    format!(
        "{foreign}. Nothing was written: every project that takes a library by path shares its `.telar/`, and what this would leave there is read by none that builds with that telar.\nInstall the cargo-telar of that telar and run this again: `{}`",
        foreign.install_command(Tool::Cli)
    )
}

fn outside(members: &[PathBuf], libraries: Vec<PathBuf>) -> Vec<PathBuf> {
    let canonical = |dir: &Path| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let members: Vec<PathBuf> = members.iter().map(|member| canonical(member)).collect();
    libraries
        .into_iter()
        .filter(|library| {
            !members.contains(&canonical(library)) && !telar_project::is_copied_by_cargo(library)
        })
        .collect()
}

/// Bakes and transpiles again before a watch loop's rebuild, which spawns its own `cargo`. What the sources get wrong is only reported, since the build that follows says it too; `Err` is why this process must not write, already reported, and the loop waits for the next edit without building.
pub(crate) fn prepare_rebuild() -> Result<(), String> {
    let sources = BuildSources::here();
    let writer = sources
        .writer()
        .inspect_err(|reason| eprintln!("[cargo-telar] error: {reason}"))?;
    super::bake::bake_sources(&sources, writer);
    super::transpile::transpile_sources(&sources, writer);
    Ok(())
}

#[cfg(test)]
#[path = "sources.test.rs"]
mod tests;
