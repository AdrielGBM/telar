//! Names the build this is as `TELAR_BUILD`: its version and the commit its sources are from, which is what tells two builds of one version apart.

use std::path::Path;
use std::process::Command;

/// Set by whoever builds from sources that carry no repository, as a system package does.
const STATED_COMMIT: &str = "TELAR_COMMIT";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed={STATED_COMMIT}");
    let version = env!("CARGO_PKG_VERSION");
    let build = match stated_commit()
        .or_else(packaged_commit)
        .or_else(checked_out_commit)
    {
        Some(commit) => format!("{version} ({})", &commit[..commit.len().min(9)]),
        None => version.to_string(),
    };
    println!("cargo::rustc-env=TELAR_BUILD={build}");
}

/// Ahead of what the sources say, which can be another repository's they were copied into.
fn stated_commit() -> Option<String> {
    let commit = std::env::var(STATED_COMMIT).ok()?;
    let is_hash = commit.len() >= 7 && commit.bytes().all(|byte| byte.is_ascii_hexdigit());
    assert!(
        is_hash,
        "{STATED_COMMIT} is `{commit}`, and it has to be the hash of the commit these sources are from"
    );
    Some(commit)
}

/// The commit cargo recorded in the crate it packaged, which has no repository around it, or somebody else's.
fn packaged_commit() -> Option<String> {
    let info = std::fs::read_to_string(".cargo_vcs_info.json").ok()?;
    let (_, sha) = info.split_once("\"sha1\"")?;
    Some(sha.split('"').nth(1)?.to_string())
}

fn checked_out_commit() -> Option<String> {
    git(&["ls-files", "--error-unmatch", "build.rs"])?;
    let answers = git(&[
        "rev-parse",
        "HEAD",
        "--git-path",
        "HEAD",
        "--git-path",
        "logs/HEAD",
    ])?;
    let mut answers = answers.lines();
    let commit = answers.next()?.to_string();
    // A missing file would run this again on every build, and a repository can keep no log.
    for moved_with_head in answers.filter(|path| Path::new(path).is_file()) {
        println!("cargo::rerun-if-changed={moved_with_head}");
    }
    Some(commit)
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let answer = String::from_utf8(output.stdout).ok()?;
    output.status.success().then_some(answer)
}
