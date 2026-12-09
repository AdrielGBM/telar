use clap::Parser;

use super::*;
use crate::runner::cli::{Cli, TelarCommand};

fn test_args(argv: &[&str]) -> Result<TestArgs, clap::Error> {
    let cli = Cli::try_parse_from(
        ["cargo-telar", "test"]
            .iter()
            .chain(argv)
            .map(|arg| arg.to_string()),
    )?;
    match cli.command {
        Some(TelarCommand::Test(args)) => Ok(args),
        _ => panic!("not a test command"),
    }
}

#[test]
fn the_play_lens_names_one_preview_by_id() {
    let args = test_args(&["--preview", "demo--button--primary"]).unwrap();
    assert_eq!(args.preview.as_deref(), Some("demo--button--primary"));
    assert_eq!(args.a11y, A11yLevel::Error);
    assert!(!args.update_snapshots && !args.no_snapshots);
    assert_eq!(args.report, None);
}

#[test]
fn every_flag_of_a_test_run_parses() {
    let args = test_args(&[
        "-p",
        "catalogue",
        "--a11y",
        "warn",
        "--update-snapshots",
        "--report",
        "junit",
        "out/previews.xml",
    ])
    .unwrap();
    assert_eq!(args.common.package.as_deref(), Some("catalogue"));
    assert_eq!(args.a11y, A11yLevel::Warn);
    assert!(args.update_snapshots);
    let report = ReportRequest::parse(args.report.as_deref().unwrap()).unwrap();
    assert_eq!(
        report,
        ReportRequest {
            format: ReportFormat::Junit,
            path: PathBuf::from("out/previews.xml"),
        }
    );
}

#[test]
fn a_run_given_no_level_fails_on_accessibility_errors_as_the_runner_does_by_itself() {
    let args = test_args(&[]).unwrap();
    assert_eq!(args.a11y, A11yLevel::default());
    assert_eq!(args.a11y, A11yLevel::Error);
}

#[test]
fn an_unknown_level_is_refused_with_the_levels_a_run_understands() {
    let error = test_args(&["--a11y", "loud"])
        .err()
        .expect("refused")
        .to_string();
    assert!(error.contains("off, warn, error"), "{error}");
}

#[test]
fn updating_and_skipping_snapshots_are_exclusive() {
    assert!(test_args(&["--update-snapshots", "--no-snapshots"]).is_err());
    assert!(test_args(&["--a11y", "loud"]).is_err());
    assert!(test_args(&["--report", "junit"]).is_err());
}

#[test]
fn a_report_format_is_json_or_junit() {
    let parse = |values: &[&str]| {
        ReportRequest::parse(
            &values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        parse(&["json", "r.json"]).unwrap().format,
        ReportFormat::Json
    );
    let error = parse(&["xml", "r.xml"]).unwrap_err();
    assert!(error.contains("`xml`"), "{error}");
}

/// A library's run is handed the one previews test by name, after whatever came after `--`.
#[test]
fn a_library_runs_only_its_previews_test() {
    let forwarded = vec![String::from("--quiet")];
    assert_eq!(run_arguments(false, &forwarded), ["--quiet"]);
    assert_eq!(
        run_arguments(true, &forwarded),
        ["--quiet", "__telar_library_previews", "--nocapture"]
    );
}

/// A package with an app and a library whose generated `home.rs` has a type error on its second line, which the map places on line 2 of `src/home.rsx`.
fn broken_app(dir: &Path) {
    let build = dir.join(".telar/build");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let files = [
        (
            "Cargo.toml",
            "[package]\nname = \"broken\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n",
        ),
        (
            "src/lib.rs",
            "#[path = \"../.telar/build/home.rs\"]\npub mod home;\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
        ("src/home.rsx", "[logic]\nlet count: u32 = \"zero\";\n"),
        (
            ".telar/build/home.rs",
            "pub fn home() {\n    let _count: u32 = \"zero\";\n}\n",
        ),
    ];
    for (relative, contents) in files {
        std::fs::write(dir.join(relative), contents).unwrap();
    }
    let map = telar_transpiler::SourceMap::new(vec![None, Some(1), None], vec![]);
    std::fs::write(build.join("home.rs.map"), map.to_json()).unwrap();
}

/// A compile error in what `cargo telar test` builds, an application's binary or a library's test harness, is reported on the `.rsx` line it came from.
#[test]
fn a_compile_error_in_what_the_test_builds_is_reported_on_its_rsx_line() {
    let scratch = tempfile::tempdir().unwrap();
    let package = scratch.path().join("broken");
    broken_app(&package);
    for library in [false, true] {
        let mut build = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        build
            .args(build_invocation(library, &[]))
            .current_dir(&package)
            .env("CARGO_TARGET_DIR", scratch.path().join("target"))
            .env("CARGO_NET_OFFLINE", "true");
        let (status, report) = crate::runner::artifacts::run_with_diagnostics(&mut build).unwrap();
        let text = report.render(false);
        assert!(!status.success(), "{text}");
        assert!(
            text.replace('\\', "/").contains("broken/src/home.rsx:2"),
            "library: {library}\n{text}"
        );
    }
}

#[test]
fn the_run_is_told_everything_through_its_environment() {
    let env = TestEnv {
        filter: None,
        a11y: A11yLevel::Off,
        snapshots: "update",
        package_dir: PathBuf::from("/repo/apps/demo"),
        target_dir: PathBuf::from("/repo/target"),
        settings: SnapshotSettings {
            channel_tolerance: Some(3),
            max_differing_pixels: None,
        },
    };
    let vars = env.vars();
    let value = |name: &str| {
        vars.iter()
            .find(|(var, _)| *var == name)
            .unwrap_or_else(|| panic!("{name} is not set"))
            .1
            .clone()
    };
    assert_eq!(
        value(TEST_PREVIEW_VAR),
        None,
        "a filter the shell left set is cleared"
    );
    assert_eq!(value(TEST_A11Y_VAR).as_deref(), Some("off"));
    assert_eq!(value(TEST_SNAPSHOTS_VAR).as_deref(), Some("update"));
    assert_eq!(
        value(TEST_PACKAGE_DIR_VAR).as_deref(),
        Some("/repo/apps/demo")
    );
    assert_eq!(value(TEST_TARGET_DIR_VAR).as_deref(), Some("/repo/target"));
    assert_eq!(value(TEST_TOLERANCE_CHANNEL_VAR).as_deref(), Some("3"));
    assert_eq!(value(TEST_TOLERANCE_PIXELS_VAR), None);
}

#[test]
fn a_requested_report_is_written_from_the_one_the_run_left() {
    let root = std::env::temp_dir().join(format!("cargo_telar_report_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let written = root.join("report.json");
    std::fs::write(
        &written,
        r#"{"test": {"previews": [{"id": "demo--a", "cells": [{"id": "demo--a", "passed": true}]}], "errors": []}}"#,
    )
    .unwrap();

    let json = ReportRequest {
        format: ReportFormat::Json,
        path: root.join("copy/report.json"),
    };
    json.write_from(&written).unwrap();
    assert_eq!(
        std::fs::read_to_string(&json.path).unwrap(),
        std::fs::read_to_string(&written).unwrap()
    );
    let junit = ReportRequest {
        format: ReportFormat::Junit,
        path: root.join("junit.xml"),
    };
    junit.write_from(&written).unwrap();
    let xml = std::fs::read_to_string(&junit.path).unwrap();
    assert!(xml.contains("tests=\"1\" failures=\"0\""), "{xml}");

    let missing = junit.write_from(&root.join("absent.json")).unwrap_err();
    assert!(missing.contains("left no report"), "{missing}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_feature_a_test_run_injects_is_one_a_project_can_lock() {
    assert!(crate::runner::config::TOOLING_FEATURES.contains(&TEST_FEATURE));
}

#[test]
fn a_successful_cargo_run_that_wrote_no_report_fails() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(
        exit_code(Some(0), false, &root.path().join("report.json"), None),
        1
    );
    assert_eq!(
        exit_code(Some(0), true, &root.path().join("report.json"), None),
        1
    );
}

/// A library that never wrote the macro compiles and passes `cargo test` with nothing run, so the failure has to say what to write.
#[test]
fn a_library_whose_run_wrote_no_report_is_told_to_write_library_previews() {
    let written = Path::new("target/telar-snapshots/report.json");
    let message = no_report(true, written);
    assert!(
        message.contains("`telar::library_previews!();`"),
        "{message}"
    );
    assert!(
        !no_report(false, written).contains("library_previews"),
        "an application's run is tested by its binary"
    );
}

#[test]
fn a_run_that_wrote_its_report_exits_as_cargo_did() {
    let root = tempfile::tempdir().unwrap();
    let written = root.path().join("report.json");
    std::fs::write(&written, r#"{"test": {"previews": [], "errors": []}}"#).unwrap();
    assert_eq!(exit_code(Some(0), false, &written, None), 0);
    assert_eq!(exit_code(Some(101), false, &written, None), 101);
    assert_eq!(exit_code(None, false, &written, None), 1);
}

#[test]
fn a_report_copy_that_cannot_be_written_fails_the_run() {
    let root = tempfile::tempdir().unwrap();
    let written = root.path().join("report.json");
    std::fs::write(&written, r#"{"test": {"previews": [], "errors": []}}"#).unwrap();
    let into_a_directory = ReportRequest {
        format: ReportFormat::Json,
        path: root.path().to_path_buf(),
    };
    assert_eq!(
        exit_code(Some(0), false, &written, Some(&into_a_directory)),
        1
    );
    let not_json = root.path().join("not-json.json");
    std::fs::write(&not_json, "{").unwrap();
    let junit = ReportRequest {
        format: ReportFormat::Junit,
        path: root.path().join("junit.xml"),
    };
    assert_eq!(exit_code(Some(0), false, &not_json, Some(&junit)), 1);
}
