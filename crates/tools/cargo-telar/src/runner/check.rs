//! `cargo telar check` — cargo's own diagnostics, re-pointed at the `.rsx` that produced them.
//!
//! The mapping itself lives in [`super::diagnostics`], which the `cargo telar dev` rebuild loop shares.

use std::process::Command;

use super::artifacts::run_with_diagnostics;
use super::cli::{CheckArgs, Target};
use super::config::{Chosen, PackageError, resolve_package};
use super::diagnostics;
use super::package::WASM_TARGET;
use super::{chosen_target, frontend_args, package_args};

pub(crate) fn run_check_cmd(args: CheckArgs) {
    let CheckArgs {
        common,
        all_targets,
    } = args;
    let mut cargo_args = vec!["check".to_string(), "--message-format=json".to_string()];
    if let Some(package) = &common.package {
        cargo_args.push("-p".to_string());
        cargo_args.push(package.clone());
    }
    if let Some(features) = &common.features {
        cargo_args.push("--features".to_string());
        cargo_args.push(features.clone());
    }
    // A workspace root with no package of its own names no target, and is checked for the host.
    let chosen = match resolve_package(&package_args(&common)) {
        Err(PackageError::NoPackage { .. }) if common.target.is_none() => None,
        _ => Some(chosen_target(&common)),
    };
    // Without this a check answers for the package's `default` frontend whatever was asked about.
    if let Some(Chosen { target, renderer }) = chosen
        && (common.target.is_some() || target == Target::Web)
    {
        let selected = frontend_args(target, renderer, &cargo_args);
        cargo_args.extend(selected);
        // The browser frontends are target-gated, so naming one for a host check checks nothing at all. `--lib` because a browser loads a module, and the binary beside it need not compile for wasm.
        if target == Target::Web {
            cargo_args.push("--target".to_string());
            cargo_args.push(WASM_TARGET.to_string());
            if !all_targets {
                cargo_args.push("--lib".to_string());
            }
        }
    }
    super::config::warn_if_tooling_unlocked(&cargo_args, &["telar/previews"]);
    super::config::warn_if_features_moved(&cargo_args);
    // A `[preview]` is markup the author wrote, so a check that skipped it would report nothing about the one block most likely to be half-finished. It is the only command that asks for previews without going on to render them.
    cargo_args.push("--features".to_string());
    cargo_args.push("telar/previews".to_string());
    if all_targets {
        cargo_args.push("--all-targets".to_string());
    }
    cargo_args.extend(common.cargo_args);

    let mut cmd = Command::new("cargo");
    cmd.args(&cargo_args);
    let (status, mut report) = match run_with_diagnostics(&mut cmd) {
        Ok(ran) => ran,
        Err(message) => {
            eprintln!("[cargo-telar] {message}");
            std::process::exit(1);
        }
    };

    report.add_all_semantic();
    report.add_all_prelude_problems();
    report.add_all_previews_include_problems();
    report.add_all_rust_views();

    if report.has_diagnostics() {
        eprintln!();
        eprint!("{}", report.render(true));
    }

    std::process::exit(exit_code(status.code(), report.has_errors()));
}

fn exit_code(cargo_code: Option<i32>, report_has_errors: bool) -> i32 {
    match cargo_code {
        Some(0) if !report_has_errors => 0,
        Some(code) if code != 0 => code,
        _ => 1,
    }
}

impl diagnostics::Report {
    /// The `.rsx` checks the language server runs, over every source in the workspace.
    ///
    /// Here rather than only in the editor because the two disagreed: an undeclared style class or an i18n key the catalog does not hold was underlined in VS Code and compiled clean from a terminal, so a project could pass its own check and still be wrong on the screen of whoever opened it.
    ///
    /// They are markup checks, not type checks — cargo answers for the Rust — so they run whether or not cargo found anything.
    fn add_all_semantic(&mut self) {
        let dir = super::config::find_package_dir(&[]);
        let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
        for member in telar_project::workspace_member_dirs(&root) {
            self.add_member_semantic(&member);
        }
    }

    fn add_member_semantic(&mut self, member: &std::path::Path) {
        let keys = telar_baker::catalog_keys(member);
        let catalog = telar_diagnostics::CatalogView::of(&keys);
        for rsx in telar_project::find_rsx_files(&member.join("src")) {
            let Ok(source) = std::fs::read_to_string(&rsx) else {
                continue;
            };
            // A file that does not parse is reported by the macro, on the line it broke, with the text the parser produced. Saying it twice from two processes only makes the second one look like a different problem.
            let Ok(document) = telar_parser::parse(&source) else {
                continue;
            };
            let imported = telar_transpiler::resolve_style_imports(
                &rsx,
                &member.join("src"),
                &document.style,
                &|path| std::fs::read_to_string(path).ok(),
            );
            self.add_semantic(
                &rsx,
                telar_diagnostics::semantic_diagnostics(
                    &document,
                    catalog.as_ref(),
                    &imported.class_names(),
                ),
            );
        }
    }

    /// The `[telar] prelude` entries each package with `.rsx` sources cannot reach, on the `telar.toml` lines that declare them.
    ///
    /// Checked against `Cargo.toml` rather than left to rustc, whose answer is an unresolved import in every generated file and no word about the key that caused it. An unreadable `telar.toml` is skipped: the transpile reports that, with the line serde names.
    fn add_all_prelude_problems(&mut self) {
        let dir = super::config::find_package_dir(&[]);
        let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
        for member in telar_project::workspace_member_dirs(&root) {
            if telar_project::find_rsx_files(&member.join("src")).is_empty() {
                continue;
            }
            if let Ok(problems) = telar_project::prelude_problems(&member) {
                self.add_prelude_problems(&problems);
            }
        }
    }

    /// Where each package that keeps its views in `.rsx` builds one in Rust, as its `[telar.views]` asks. An unreadable `telar.toml` is skipped, as the transpile reports it.
    fn add_all_rust_views(&mut self) {
        let dir = super::config::find_package_dir(&[]);
        let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
        for member in telar_project::workspace_member_dirs(&root) {
            self.add_member_rust_views(&member);
        }
    }

    fn add_member_rust_views(&mut self, member: &std::path::Path) {
        let Ok(manifest) = telar_project::TelarManifest::load(member) else {
            return;
        };
        let views = manifest.telar.views;
        let level = match views.in_rust {
            telar_project::RustViews::Allow => return,
            telar_project::RustViews::Warn => "warning",
            telar_project::RustViews::Fail => "error",
        };
        let logic: Vec<telar_project::Logic> = telar_project::find_rsx_files(&member.join("src"))
            .into_iter()
            .filter(|path| !path.to_string_lossy().ends_with(".preview.rsx"))
            .filter_map(|path| {
                let source = std::fs::read_to_string(&path).ok()?;
                let logic = telar_parser::parse(&source).ok()?.logic;
                Some(telar_project::Logic {
                    path,
                    first_line: logic.start_line,
                    source: logic.source,
                })
            })
            .collect();
        self.add_rust_views(&telar_project::rust_views(member, &views, &logic), level);
    }

    /// The `[telar.previews] include` entries each package cannot reach, on the `telar.toml` lines that declare them, rather than as the unresolved path inside what `app!` expands to.
    fn add_all_previews_include_problems(&mut self) {
        let dir = super::config::find_package_dir(&[]);
        let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
        for member in telar_project::workspace_member_dirs(&root) {
            if let Ok(problems) = telar_project::previews_include_problems(&member) {
                self.add_previews_include_problems(&problems);
            }
        }
    }
}

#[cfg(test)]
#[path = "check.test.rs"]
mod tests;
