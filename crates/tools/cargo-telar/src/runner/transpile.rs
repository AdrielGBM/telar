//! `cargo telar transpile` and the single point that runs it before every subcommand that goes on to compile.
//!
//! The same discipline as the bake next door, and downstream of it: a `src:"…"` resolves against the baked artifact, so transpiling first would freeze whatever the last bake left. Every route in this binary that spawns `cargo` bakes and then transpiles, in that order.
//!
//! Every flavor is written on every run. Which one a build will read is not known here — `cargo telar dev` picks one, a plain `cargo build` after it picks the other — and producing one is a parse and a codegen over files that are already in the page cache. Guessing wrong would be worse than free: the build would be refused for an artifact this could have written.
//!
//! **The CLI produces, the build wires.** Beside the Rust of every `.rsx` this writes the module tree that wires it and the hand-written `.rs` modules, and sweeps what neither accounts for. The macro reads all of it and writes nothing, which is what lets a published library be compiled from a registry copy no build may modify.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use telar_project::BuildFlavor;
use telar_transpiler::PackageOptions;

use super::config::find_package_dir;

/// The executable this process runs and when it was last written, as it stood at startup.
#[derive(Clone, Debug)]
pub(crate) struct OwnBuild {
    exe: PathBuf,
    written: SystemTime,
}

impl OwnBuild {
    fn read(exe: PathBuf) -> Option<Self> {
        let written = std::fs::metadata(&exe).and_then(|m| m.modified()).ok()?;
        Some(Self { exe, written })
    }

    /// Why a transpiler this old must not write: the executable was rebuilt since, so output it writes may undo what the newer one wrote.
    pub(crate) fn outdated(&self) -> Option<String> {
        let now = std::fs::metadata(&self.exe).and_then(|m| m.modified()).ok();
        (now != Some(self.written)).then(|| {
            format!(
                "{} was rebuilt after this session started, so its transpiler is out of date and nothing was transpiled: restart this cargo telar command",
                self.exe.display()
            )
        })
    }
}

// Read once at startup, because on Linux a rebuilt executable leaves `current_exe` naming the deleted file this process still runs.
static OWN_BUILD: OnceLock<Option<OwnBuild>> = OnceLock::new();

/// Remembers which build of this executable is running; called first thing, before anything could rebuild it.
pub(crate) fn note_own_build() {
    OWN_BUILD.get_or_init(|| std::env::current_exe().ok().and_then(OwnBuild::read));
}

/// Why this process must not transpile, when its executable was rebuilt after it started.
pub(crate) fn outdated() -> Option<String> {
    OWN_BUILD.get()?.as_ref()?.outdated()
}

/// Transpiles every workspace member's `.rsx`, in both build flavors, and says whether every one of them transpiled. A process whose executable was rebuilt since it started writes nothing and says so (see [`outdated`]).
///
/// A failure is reported here and recorded for the macro (see [`telar_project::BuildFailure`]) rather than ending the process: the watch loops call this between rebuilds and must survive a typo, and the build that follows reports the same error through the compiler.
pub(crate) fn transpile_workspace() -> bool {
    if let Some(reason) = outdated() {
        eprintln!("[cargo-telar] error: {reason}");
        return false;
    }
    let dir = find_package_dir(&[]);
    let workspace_root = telar_project::find_workspace_root(&dir).unwrap_or_else(|| dir.clone());
    let telar_version = telar_project::resolve_telar_version(&workspace_root)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    super::config::warn_if_foreign_version(&telar_version);
    let producer = format!("cargo-telar {}", env!("CARGO_PKG_VERSION"));

    // Collected before judging, so a failing member does not stop the ones after it from being transpiled and reported.
    let members = telar_project::workspace_member_dirs(&workspace_root);
    for member in &members {
        for warning in telar_project::orphan_test_warnings(member) {
            eprintln!("[cargo-telar] warning: {}: {warning}", member.display());
        }
    }
    let transpiled: Vec<Transpiled> = members
        .iter()
        .map(|member| transpile_member(member, &producer, &telar_version))
        .collect();
    let refused: usize = transpiled.iter().map(|member| member.refused.len()).sum();
    if refused > 0 {
        eprintln!(
            "[cargo-telar] error: {}",
            telar_project::refused_count(refused)
        );
    }
    transpiled.iter().all(|member| member.clean)
}

/// How one member's transpile went, everything wrong with it already reported.
pub(super) struct Transpiled {
    /// Whether every flavor was written and answers for the sources.
    pub(super) clean: bool,
    /// The `.rsx` files refused, each once whatever the flavors that refused it.
    pub(super) refused: BTreeSet<PathBuf>,
}

impl Transpiled {
    fn new(clean: bool) -> Self {
        Self {
            clean,
            refused: BTreeSet::new(),
        }
    }
}

/// Transpiles one member in every flavor and writes the module tree each flavor's placement sites `include!`. Not clean when a `.rsx` was refused or the output could not be written; a package with no markup and no placement macro is trivially fine.
///
/// Every flavor, a `[telar] library` included: the workspace's own `cargo telar dev` builds a sibling library as a dependency, which the macro wires from its Plain output whatever was asked, and a build that selects the library reads the flavor it asked for.
///
/// This is the only writer of a member's generated directories, so it also sweeps them: whatever a flavor's directory holds that this run neither transpiled nor placed belongs to a `.rsx` or a module that is gone. A flavor that failed keeps its last output, which the build is refused against anyway.
pub(super) fn transpile_member(member: &Path, producer: &str, telar_version: &str) -> Transpiled {
    let src_dir = member.join("src");
    let has_markup = !telar_project::find_rsx_files(&src_dir).is_empty();
    let placed = telar_project::invokes_placement_macro(&src_dir);
    if !has_markup && !placed {
        return Transpiled::new(true);
    }
    let name = member
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("package");
    let telar = match telar_project::TelarManifest::load(member) {
        Ok(manifest) => manifest.telar,
        Err(e) => {
            eprintln!("[cargo-telar] error: {e}");
            return Transpiled::new(false);
        }
    };
    // Loaded, never baked: the bake already ran, and a `src:"…"` the artifact cannot answer for is an error the macro puts on its own `.rsx` line rather than one this pass can act on.
    let assets = telar_project::AssetContext::load(member, &telar, telar_version);
    let theme = telar_transpiler::resolve_theme_type(member, &telar);
    let prelude = telar.prelude();
    let library = telar.library;

    let mut reported: Vec<String> = Vec::new();
    let mut outcome = Transpiled::new(true);
    for flavor in BuildFlavor::ALL {
        let generated_dir = telar_project::generated_dir(member, flavor);
        let mut live: HashSet<PathBuf> = HashSet::new();
        if has_markup {
            let files = match telar_transpiler::transpile_package(&PackageOptions {
                src_dir: &src_dir,
                theme_type: theme.as_deref(),
                assets: Some(&assets),
                prelude,
                library,
                flavor,
            }) {
                Ok(files) => files,
                Err(errors) => {
                    outcome.clean = false;
                    outcome
                        .refused
                        .extend(errors.iter().map(|error| error.path().to_path_buf()));
                    let failure = errors.to_build_failure(&src_dir);
                    for refusal in &failure.refused {
                        if !reported.contains(&refusal.message) {
                            eprintln!("[cargo-telar] error: {}", refusal.message);
                            reported.push(refusal.message.clone());
                        }
                    }
                    if let Err(e) = telar_project::write_build_failure(member, flavor, &failure) {
                        eprintln!(
                            "[cargo-telar] warning: could not record {name}'s transpile error: {e}"
                        );
                    }
                    continue;
                }
            };
            telar_project::clear_build_failure(member, flavor);
            match telar_transpiler::write_package(&files, &generated_dir) {
                Ok(written) => live.extend(written),
                Err(e) => {
                    eprintln!(
                        "[cargo-telar] warning: could not write {name}'s generated Rust: {e}"
                    );
                    outcome.clean = false;
                    return outcome;
                }
            }
            let index = telar_transpiler::build_index(
                &files,
                &src_dir,
                theme.as_deref(),
                prelude,
                producer,
                telar_version,
            );
            if let Err(e) = telar_project::write_build_index(member, flavor, &index) {
                eprintln!("[cargo-telar] warning: could not write {name}'s build index: {e}");
                outcome.clean = false;
            }
        }
        if placed {
            let tree = telar_project::ModuleTree::discover(
                &src_dir,
                &generated_dir,
                flavor.site_file_name(),
                telar.module_visibility(),
            );
            for problem in tree.problems() {
                outcome.clean = false;
                if !reported.contains(problem) {
                    eprintln!("[cargo-telar] error: {problem}");
                    reported.push(problem.clone());
                }
            }
            match tree.write() {
                Ok(written) => live.extend(written),
                Err(e) => {
                    eprintln!("[cargo-telar] warning: could not write {name}'s module tree: {e}");
                    outcome.clean = false;
                    return outcome;
                }
            }
        }
        telar_project::prune_stale_generated(&generated_dir, &live);
    }
    let sites: HashSet<PathBuf> = match placed {
        true => telar_project::placement_sites(&src_dir)
            .into_iter()
            .collect(),
        false => HashSet::new(),
    };
    telar_project::prune_stale_sites(&src_dir, &sites);
    outcome
}

#[cfg(test)]
#[path = "transpile.test.rs"]
mod tests;
