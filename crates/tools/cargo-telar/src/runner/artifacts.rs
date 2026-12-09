//! Running a cargo build and learning from its JSON messages where it put each artifact.
//!
//! Cargo already decided the profile directory, the target directory and the file names (`[lib] name`, `[[bin]] name`, `--profile`, `--target`, whatever came after `--`), and its `compiler-artifact` messages say what it decided. Rebuilding any of those paths here would be a second opinion that is wrong whenever a flag or a manifest key it does not know about is in play.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use serde::Deserialize;

use super::cargo_args::manifest_path;
use super::config::ResolvedPackage;
use super::diagnostics;

/// One `compiler-artifact` message: a target cargo built, and the files it left.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Artifact {
    manifest_path: PathBuf,
    target: ArtifactTarget,
    profile: ArtifactProfile,
    filenames: Vec<PathBuf>,
    executable: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct ArtifactTarget {
    name: String,
    kind: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct ArtifactProfile {
    /// Whether this is a test harness rather than the target itself.
    test: bool,
}

impl Artifact {
    /// The artifact a JSON message reports, or `None` for any other message.
    pub(crate) fn from_message(message: &serde_json::Value) -> Option<Self> {
        if message.get("reason")?.as_str()? != "compiler-artifact" {
            return None;
        }
        Self::deserialize(message).ok()
    }

    fn belongs_to(&self, package_dir: &Path) -> bool {
        same_file(&self.manifest_path, &package_dir.join("Cargo.toml"))
    }

    fn is(&self, kind: &str) -> bool {
        self.target.kind.iter().any(|k| k == kind)
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The `cdylib` file with `extension` that the build reported for the package in `package_dir`: the host's dynamic library ([`std::env::consts::DLL_EXTENSION`]) or a browser module (`wasm`).
pub(crate) fn cdylib(
    artifacts: &[Artifact],
    package_dir: &Path,
    extension: &str,
) -> Option<PathBuf> {
    artifacts
        .iter()
        .filter(|artifact| artifact.is("cdylib") && artifact.belongs_to(package_dir))
        .flat_map(|artifact| &artifact.filenames)
        .find(|file| file.extension().is_some_and(|ext| ext == extension))
        .cloned()
}

/// The binary the build reported for the package in `package_dir`, chosen the way `cargo run` chooses: the only one built, or else the one `default_run` names.
pub(crate) fn binary(
    artifacts: &[Artifact],
    package_dir: &Path,
    default_run: Option<&str>,
) -> Result<PathBuf, String> {
    let built: Vec<(&str, &Path)> = artifacts
        .iter()
        .filter(|artifact| {
            artifact.is("bin") && !artifact.profile.test && artifact.belongs_to(package_dir)
        })
        .filter_map(|artifact| {
            Some((
                artifact.target.name.as_str(),
                artifact.executable.as_deref()?,
            ))
        })
        .collect();
    if let [(_, only)] = built.as_slice() {
        return Ok(only.to_path_buf());
    }
    if let Some((_, chosen)) = built.iter().find(|(name, _)| Some(*name) == default_run) {
        return Ok(chosen.to_path_buf());
    }
    match built.is_empty() {
        true => Err(format!(
            "cargo reported no binary for the package in {}. Does it have a `[[bin]]`?",
            package_dir.display()
        )),
        false => {
            let names: Vec<String> = built.iter().map(|(name, _)| format!("`{name}`")).collect();
            Err(format!(
                "the package in {} builds several binaries ({}); name the one to run with `default-run` under its `[package]`.",
                package_dir.display(),
                names.join(", ")
            ))
        }
    }
}

/// The test harness `cargo test --no-run --lib` reported for the library of the package in `package_dir`.
pub(crate) fn library_test_harness(
    artifacts: &[Artifact],
    package_dir: &Path,
) -> Result<PathBuf, String> {
    artifacts
        .iter()
        .filter(|artifact| artifact.profile.test && artifact.belongs_to(package_dir))
        .find_map(|artifact| artifact.executable.clone())
        .ok_or_else(|| {
            format!(
                "cargo reported no test harness for the library in {}.",
                package_dir.display()
            )
        })
}

/// Builds with `cmd`, a cargo build printing JSON, and returns the executable `pick` finds among what it reported; on failure, why there is none, the build's own report being already on the terminal.
pub(crate) fn build_executable(
    cmd: &mut Command,
    pick: impl FnOnce(&[Artifact]) -> Result<PathBuf, String>,
) -> Result<PathBuf, String> {
    let (succeeded, report) = build_with_diagnostics(cmd);
    if !succeeded {
        return Err("The build failed.".to_string());
    }
    pick(report.artifacts()).map_err(|e| format!("The build succeeded, but {e}"))
}

/// Builds with `cmd`, a cargo build printing JSON, and returns the binary it reported for `package`, chosen as [`binary`] chooses.
pub(crate) fn build_binary(
    cmd: &mut Command,
    package: &ResolvedPackage,
) -> Result<PathBuf, String> {
    build_executable(cmd, |built| {
        binary(built, &package.package_dir, package.default_run.as_deref())
    })
}

/// Adds `--message-format=json` unless the caller already chose a format, which cargo would reject as two of them rather than honor the later one.
pub(crate) fn with_json_messages(args: &mut Vec<String>) {
    if !args.iter().any(|a| a.starts_with("--message-format")) {
        args.push("--message-format=json".to_string());
    }
}

/// Runs a cargo build and re-points whatever it says about generated Rust back onto the `.rsx` it came from; the report also carries the artifacts cargo reported.
///
/// The report is printed here, warnings included, so a build that succeeds still shows them.
pub(crate) fn build_with_diagnostics(cmd: &mut Command) -> (bool, diagnostics::Report) {
    let (succeeded, report) = match run_with_diagnostics(cmd) {
        Ok((status, report)) => (status.success(), report),
        Err(message) => {
            eprintln!("[cargo-telar] {message}");
            (false, diagnostics::Report::default())
        }
    };
    if report.has_diagnostics() {
        eprintln!();
        eprint!("{}", report.render(true));
    }
    (succeeded, report)
}

/// Runs a cargo command that prints `--message-format=json` and reads what it says into a report, every path in it resolved against the workspace cargo builds.
///
/// stdout carries the JSON message stream and is consumed here; stderr is cargo's own progress and is left on the terminal, so a build still looks like a build.
pub(crate) fn run_with_diagnostics(
    cmd: &mut Command,
) -> Result<(ExitStatus, diagnostics::Report), String> {
    let workspace_root = workspace_root(cmd)?;
    cmd.arg("--color=always")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not run cargo: {e}"))?;
    // Drained before `wait`, or a report larger than the pipe buffer deadlocks the build it is reading.
    let report = match child.stdout.take() {
        Some(stdout) => diagnostics::collect(BufReader::new(stdout), &workspace_root),
        None => diagnostics::Report::default(),
    };
    let status = child
        .wait()
        .map_err(|e| format!("could not wait for cargo: {e}"))?;
    Ok((status, report))
}

/// The root of the workspace `cmd` builds, as cargo locates it from the same directory, environment and `--manifest-path`.
///
/// rustc names a workspace member's files relative to this root whichever directory cargo was started in, so it and not the current directory is what those names are read against.
fn workspace_root(cmd: &Command) -> Result<PathBuf, String> {
    let mut locate = Command::new(cmd.get_program());
    locate.args(["locate-project", "--workspace", "--message-format", "plain"]);
    if let Some(manifest) = manifest_path(cmd.get_args()) {
        locate.arg("--manifest-path").arg(manifest);
    }
    if let Some(dir) = cmd.get_current_dir() {
        locate.current_dir(dir);
    }
    for (name, value) in cmd.get_envs() {
        match value {
            Some(value) => locate.env(name, value),
            None => locate.env_remove(name),
        };
    }
    let output = locate
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("could not run cargo: {e}"))?;
    if !output.status.success() {
        return Err("cargo could not locate the workspace to build".to_string());
    }
    let manifest = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim_end());
    manifest.parent().map(Path::to_path_buf).ok_or_else(|| {
        format!(
            "cargo located the workspace at {}, which is no manifest",
            manifest.display()
        )
    })
}

#[cfg(test)]
#[path = "artifacts.test.rs"]
mod tests;
