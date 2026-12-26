//! `cargo telar fmt` — formats a project's `.rsx` and `.rs` files.
//!
//! Two formatters behind one command, because a Telar project is two languages. `.rsx` goes through [`telar_transpiler::format`], the same function the language server serves `textDocument/formatting` from, so a file formatted from a terminal and one formatted on save come out identical. `.rs` goes to `rustfmt`, one file at a time — which is the whole reason this command exists, since `cargo fmt` walks the module tree from the crate root and a telar crate declares that tree from a macro `cargo fmt` cannot expand.

use std::path::{Path, PathBuf};

use telar_transpiler::format::{format_document, rustfmt_stdin};

use super::cli::FmtArgs;

pub(crate) fn run_fmt_cmd(args: FmtArgs) {
    let roots = if args.paths.is_empty() {
        vec![std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))]
    } else {
        args.paths.clone()
    };

    let mut sources = Vec::new();
    for root in &roots {
        collect(root, &mut sources);
    }
    sources.sort();
    sources.dedup();

    let (mut changed, mut failed) = (Vec::new(), 0);
    for path in &sources {
        let outcome = format_file(path, args.check);
        if outcome.changed {
            changed.push(path.clone());
        }
        failed += usize::from(!outcome.faults.is_empty());
        for fault in &outcome.faults {
            eprintln!("[cargo-telar] {}: {fault}", display(path));
        }
    }

    if args.check {
        for path in &changed {
            println!("{}", display(path));
        }
        let verdict = match (changed.len(), failed) {
            (0, 0) => return println!("[cargo-telar] {} files already formatted", sources.len()),
            (n, 0) => format!("{n} file(s) need formatting"),
            (0, f) => format!("{f} file(s) could not be formatted"),
            (n, f) => format!("{n} file(s) need formatting, {f} could not be formatted"),
        };
        eprintln!("[cargo-telar] {verdict}");
        std::process::exit(1);
    }
    println!(
        "[cargo-telar] formatted {} of {} files",
        changed.len(),
        sources.len()
    );
    if failed > 0 {
        std::process::exit(1);
    }
}

/// Every `.rsx` and `.rs` file Cargo compiles under `root`: the sources of each package found there or enclosing it, not every file the tree holds, so fixtures, generated corpora and scratch directories are never touched. `target/`, the generated `.telar/` tree (formatting it would be undone by the next build) and any dot-directory are skipped.
fn collect(root: &Path, out: &mut Vec<PathBuf>) {
    if root.is_file() {
        out.extend(telar_project::collect_files_by_ext(
            root,
            &["rsx", "rs"],
            &|_| true,
        ));
        return;
    }
    let mut packages = packages_under(root);
    if let Some(enclosing) = root
        .ancestors()
        .find(|dir| dir.join("Cargo.toml").is_file())
    {
        packages.push(enclosing.to_path_buf());
    }
    packages.sort();
    packages.dedup();
    for package in &packages {
        for source_root in source_roots(package) {
            let found =
                telar_project::collect_files_by_ext(&source_root, &["rsx", "rs"], &|name| {
                    name != "target" && !name.starts_with('.')
                });
            out.extend(found.into_iter().filter(|path| path.starts_with(root)));
        }
    }
}

fn packages_under(root: &Path) -> Vec<PathBuf> {
    let mut packages = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if dir.join("Cargo.toml").is_file() {
            packages.push(dir.clone());
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.path().is_dir() && name != "target" && !name.starts_with('.') {
                pending.push(entry.path());
            }
        }
    }
    packages
}

/// The places Cargo looks for a package's sources, plus the directory of every target whose `path` the manifest declares outside them.
fn source_roots(package: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = ["src", "tests", "examples", "benches"]
        .iter()
        .map(|name| package.join(name))
        .filter(|dir| dir.is_dir())
        .collect();
    let build_script = package.join("build.rs");
    if build_script.is_file() {
        roots.push(build_script);
    }
    let manifest = telar_project::CargoManifest::read(package);
    let declared = manifest
        .iter()
        .flat_map(telar_project::CargoManifest::declared_target_paths);
    for (_, declared) in declared {
        let path = package.join(declared);
        if roots.iter().any(|root| path.starts_with(root)) {
            continue;
        }
        if let Some(dir) = path.parent().filter(|dir| dir.is_dir()) {
            roots.push(dir.to_path_buf());
        }
    }
    roots
}

/// What formatting a file came to.
#[derive(Default)]
struct Outcome {
    changed: bool,
    /// Why the file, or a part of it, was left as it was written.
    faults: Vec<String>,
}

/// Formats one file. `check` reads and compares without writing.
fn format_file(path: &Path, check: bool) -> Outcome {
    let mut outcome = Outcome::default();
    match write_formatted(path, check, &mut outcome.faults) {
        Ok(changed) => outcome.changed = changed,
        Err(fault) => outcome.faults.push(fault),
    }
    outcome
}

/// Formats what `path` holds and answers whether that changed it, with each part of it that could not be formatted told to `faults`.
fn write_formatted(path: &Path, check: bool, faults: &mut Vec<String>) -> Result<bool, String> {
    let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let formatted = match path.extension().and_then(|e| e.to_str()) {
        Some("rsx") => {
            let formatted = format_document(&source).map_err(|e| e.to_string())?;
            faults.extend(formatted.left.iter().map(ToString::to_string));
            formatted.source
        }
        _ => rustfmt_stdin(&source)?,
    };
    if formatted == source {
        return Ok(false);
    }
    if !check {
        fs_atomic::write_atomically(path, formatted.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

fn display(path: &Path) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok().map(Path::to_path_buf))
        .unwrap_or_else(|| path.to_path_buf())
        .display()
        .to_string()
}

#[cfg(test)]
#[path = "fmt.test.rs"]
mod tests;
