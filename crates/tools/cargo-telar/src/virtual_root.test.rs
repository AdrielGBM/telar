//! `cargo telar` run at the root of a workspace that has no package of its own, by the commands that compile nothing: what they say is about the packages the workspace holds.

use std::path::Path;
use std::process::{Command, Output};

const CARD: &str = "[logic]\npub struct Props {\n    pub title: String,\n}\n\n[view]\nbox\n";

fn workspace(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a file is in a directory"))
            .expect("the directory is made");
        std::fs::write(path, text).expect("the file is written");
    };
    write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"apps/*\", \"crates/*/*\"]\n",
    );
    for (member, name) in [("apps/studio", "studio"), ("crates/kit/panels", "panels")] {
        write(
            &format!("{member}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        );
        write(&format!("{member}/src/lib.rs"), "");
    }
    for (path, text) in files {
        write(path, text);
    }
    dir
}

fn telar(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-telar"))
        .arg("telar")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("cargo-telar starts")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn docs_describes_the_components_of_every_package() {
    let root = workspace(&[
        ("apps/studio/src/card.rsx", CARD),
        ("crates/kit/panels/src/dock.rsx", CARD),
    ]);
    let docs = telar(root.path(), &["docs", "card", "dock"]);
    assert!(docs.status.success(), "{}", stderr(&docs));
    let text = stdout(&docs);
    assert!(text.contains("`studio::card::card`"), "{text}");
    assert!(text.contains("`panels::dock::dock`"), "{text}");
    assert_eq!(stderr(&docs), "");
}

#[test]
fn docs_of_one_package_leaves_the_others_out() {
    let root = workspace(&[
        ("apps/studio/src/card.rsx", CARD),
        ("crates/kit/panels/src/dock.rsx", CARD),
    ]);
    let docs = telar(root.path(), &["docs", "-p", "panels", "--list"]);
    let text = stdout(&docs);
    assert!(text.contains("- `dock`"), "{text}");
    assert!(!text.contains("- `card`"), "{text}");
}

#[test]
fn docs_of_a_package_the_workspace_does_not_have_is_refused() {
    let root = workspace(&[("apps/studio/src/card.rsx", CARD)]);
    let docs = telar(root.path(), &["docs", "-p", "nowhere"]);
    assert!(!docs.status.success());
    assert_eq!(stdout(&docs), "");
    assert!(stderr(&docs).contains("`nowhere`"), "{}", stderr(&docs));
}

#[test]
fn docs_that_describes_no_component_says_so() {
    let root = workspace(&[]);
    for args in [&["docs"][..], &["docs", "-p", "panels"], &["docs", "box"]] {
        let docs = telar(root.path(), args);
        assert!(docs.status.success(), "{}", stderr(&docs));
        assert!(stdout(&docs).contains("### `box`"));
        assert!(
            stderr(&docs).contains("no component is described"),
            "{args:?}: {}",
            stderr(&docs)
        );
    }
}

#[test]
fn doctor_reports_what_is_wrong_in_a_package_of_the_workspace() {
    let root = workspace(&[
        ("apps/studio/src/card.rsx", CARD),
        (
            "apps/studio/telar.toml",
            "[telar]\nprelude = [\"panels\"]\n",
        ),
    ]);
    let doctor = telar(root.path(), &["doctor"]);
    let text = stdout(&doctor);
    assert!(!doctor.status.success(), "{text}");
    let place = format!("studio{}telar.toml:2", std::path::MAIN_SEPARATOR);
    assert!(text.contains(&place), "{text}");
}

#[test]
fn doctor_asks_the_tooling_of_an_application_and_not_of_a_library() {
    let root = workspace(&[
        ("apps/studio/src/card.rsx", CARD),
        ("crates/kit/panels/telar.toml", "[telar]\nlibrary = true\n"),
    ]);
    let text = stdout(&telar(root.path(), &["doctor"]));
    assert!(text.contains("Package `panels`"), "{text}");
    assert!(
        text.contains("cargo add -p studio telar-workshop"),
        "{text}"
    );
    assert!(!text.contains("cargo add -p panels"), "{text}");
}
