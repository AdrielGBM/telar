//! `cargo telar bake` and the single point that runs it before every subcommand that goes on to compile.
//!
//! Only the workspace half lives here: baking each package [`BuildSources`] names, in order, and reporting it. Baking one package is `telar-baker`'s, because `telar-analyzer` bakes too and neither binary can depend on the other.

use std::path::Path;

use telar_baker::{BakeProblem, BakeReport, CatalogReport, Origin, ProblemKind, Problems};

use super::sources::BuildSources;

/// Bakes the `.rsx` asset references and translation catalogs of every package of `sources`, answering whether each baked without an error.
///
/// Called once from [`super::run`], before dispatching to any subcommand that goes on to invoke `cargo`, and again by each watch loop through [`super::sources::prepare_rebuild`], since a loop spawns its own `cargo` per rebuild. **Every place in this binary that spawns `cargo` is a build route**, and a build route that has not baked compiles against a stale artifact — or, since the macro checks hashes, fails. A new one either calls this first or sits downstream of a call that did.
///
/// An error is printed here and left to the caller to act on: a one-off command exits on it, while a watch loop goes on to the build, whose `compile_error!` points at the `.rsx` line, and waits for the next edit.
///
/// Packages bake after the packages they are built with, and each is told every crate it is built with, so its icon notice merges the records those crates' bakes leave.
pub(crate) fn bake_sources(sources: &BuildSources) -> bool {
    let mut clean = true;
    let telar_version = &sources.telar_version;
    let producer = format!("cargo-telar {}", env!("CARGO_PKG_VERSION"));
    let graph_problem = sources.graph_problem.as_ref();
    if let Some(problem) = graph_problem {
        eprintln!(
            "[cargo-telar] error: {}",
            render(problem, &sources.workspace_root)
        );
        clean = false;
    }
    for package in sources.packages() {
        let name = package
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("package");
        // Both bakes below read it and would each report it, so it is reported once here instead.
        match package_manifest(&package, graph_problem) {
            PackageManifest::Loaded => {}
            PackageManifest::Broken(problem) => {
                eprintln!(
                    "[cargo-telar] error: {name}: {}",
                    render(&problem, &package)
                );
                clean = false;
                continue;
            }
            PackageManifest::ReportedByGraph => {
                clean = false;
                continue;
            }
        }
        let dependencies = sources.icon_dependencies(&package);
        if let Some(report) = telar_baker::bake_package_with(
            &package,
            &producer,
            telar_version,
            dependencies.as_deref(),
        ) {
            for line in asset_lines(&report, name, &package) {
                eprintln!("{line}");
            }
            clean &= !report.problems.has_errors();
        }
        match telar_baker::bake_catalog(&package, &producer, telar_version) {
            Ok(Some(report)) => {
                for line in catalog_lines(&report, name, &package) {
                    eprintln!("{line}");
                }
                clean &= !report.problems.has_errors();
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("[cargo-telar] error: {name}: {e}");
                clean = false;
            }
        }
    }
    clean
}

enum PackageManifest {
    Loaded,
    Broken(BakeProblem),
    /// The dependency graph could not be built over this same file, and said so already.
    ReportedByGraph,
}

fn package_manifest(package: &Path, graph_problem: Option<&BakeProblem>) -> PackageManifest {
    let Err(error) = telar_project::TelarManifest::load(package) else {
        return PackageManifest::Loaded;
    };
    let problem = BakeProblem::new(
        ProblemKind::Manifest(error),
        package.join(telar_project::MANIFEST_FILENAME),
    );
    match graph_problem {
        Some(reported) if same_file(&reported.file, &problem.file) => {
            PackageManifest::ReportedByGraph
        }
        _ => PackageManifest::Broken(problem),
    }
}

// The graph names a crate by the directory `cargo metadata` gives, a package by its workspace glob, so the two spellings can differ.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn asset_lines(report: &BakeReport, name: &str, package_dir: &Path) -> Vec<String> {
    let baked = report.changed.then(|| format!("{} asset(s)", report.baked));
    report_lines(&report.problems, baked, name, package_dir)
}

fn catalog_lines(report: &CatalogReport, name: &str, package_dir: &Path) -> Vec<String> {
    let baked = report
        .changed
        .then(|| format!("{} translation key(s)", report.keys));
    report_lines(&report.problems, baked, name, package_dir)
}

/// What `cargo telar bake` prints for one bake of a package: its warnings, what it baked when that changed, then its errors.
fn report_lines(
    problems: &Problems,
    baked: Option<String>,
    name: &str,
    package_dir: &Path,
) -> Vec<String> {
    let warnings = problems
        .warnings()
        .map(|problem| format!("[cargo-telar] warning: {}", render(problem, package_dir)));
    let baked = baked.map(|baked| format!("[cargo-telar] Baked {baked} for {name}"));
    let errors = problems.errors().map(|problem| {
        format!(
            "[cargo-telar] error: {name}: {}",
            render(problem, package_dir)
        )
    });
    warnings.chain(baked).chain(errors).collect()
}

pub(crate) fn render(problem: &BakeProblem, package_dir: &Path) -> String {
    match problem.origin() {
        Some(Origin::Line(line)) => {
            let file = problem
                .file
                .strip_prefix(package_dir)
                .unwrap_or(&problem.file);
            format!("{}:{line}: {problem}", file.display())
        }
        Some(Origin::Asset(_)) | None => problem.to_string(),
    }
}

#[cfg(test)]
#[path = "bake.test.rs"]
mod tests;
