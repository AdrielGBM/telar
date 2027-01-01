use super::*;

/// The `help:` line is where rustc puts what to actually do, and it used to be read off the wire and dropped — leaving the half of a type error that says there is a problem without the half that says what the fix is.
#[test]
fn help_and_note_children_survive_the_remap() {
    let message = serde_json::json!({
        "level": "error",
        "message": "mismatched types",
        "children": [
            { "level": "help", "message": "consider borrowing here" },
            { "level": "note", "message": "expected `&str`, found `String`" },
            { "level": "error", "message": "not a child worth repeating" },
        ],
    });
    let notes = notes_of(&message);
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].level, "help");
    assert_eq!(notes[1].message, "expected `&str`, found `String`");
}

#[test]
fn ansi_is_stripped_for_the_in_window_banner() {
    assert_eq!(
        strip_ansi("\x1b[1;31merror\x1b[0m: mismatched types"),
        "error: mismatched types"
    );
}

/// Whether the report points at `suffix`, written with `/` whatever the platform spells it with. A frame carries a real mapped path, so on Windows it arrives with backslashes and a literal `src/home.rsx` never matches — which is a fact about the separator and not about the mapping under test.
fn points_at(text: &str, suffix: &str) -> bool {
    text.replace('\\', "/").contains(suffix)
}

/// Lays out a package the way a hot-reload build leaves one: the `.rsx` the author wrote, the generated `.rs` nobody wrote, and the map between them. Returns the package root.
fn fake_package(tag: &str, rsx: &str, generated: &str, map: SourceMap) -> PathBuf {
    let root = std::env::temp_dir().join(format!("telar_diag_{tag}_{}", std::process::id()));
    lay_out_package(&root, rsx, generated, map);
    root
}

fn lay_out_package(root: &Path, rsx: &str, generated: &str, map: SourceMap) {
    let build = root.join(".telar/build-hot");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/home.rsx"), rsx).unwrap();
    std::fs::write(build.join("home.rs"), generated).unwrap();
    std::fs::write(build.join("home.rs.map"), map.to_json()).unwrap();
}

/// A workspace root for spans whose file is never read, so only how a relative name is joined to it matters.
const WORKSPACE: &str = "/work";

/// A rustc span naming `file` exactly as given, the way cargo passes it on: relative to the workspace root for a member, absolute otherwise.
fn message_in(file: &str, line: u64) -> String {
    serde_json::json!({
        "reason": "compiler-message",
        "message": {
            "level": "error",
            "message": "mismatched types",
            "rendered": format!("error: mismatched types\n --> {file}:{line}\n"),
            "spans": [{ "file_name": file, "line_start": line, "is_primary": true }],
        },
    })
    .to_string()
}

fn places(report: &Report) -> Vec<(PathBuf, usize)> {
    report
        .projected
        .iter()
        .map(|item| (item.source.clone(), item.line))
        .collect()
}

/// rustc names a member's files from the workspace root wherever cargo was started, so a relative name and the absolute one it stands for reach the same `.rsx` line, in a member nested in a workspace as much as in a package that is its own.
#[test]
fn a_relative_and_an_absolute_rustc_path_reach_the_same_rsx_line() {
    let workspace = std::env::temp_dir().join(format!("telar_diag_ws_{}", std::process::id()));
    let standalone = std::env::temp_dir().join(format!("telar_diag_lone_{}", std::process::id()));
    let rsx = "[logic]\nlet n = signal(0);\n";
    let generated = "fn home() {\n    let n = signal(0);\n}\n";
    let map = || SourceMap::new(vec![None, Some(1), None], vec![]);
    lay_out_package(&workspace.join("apps/app"), rsx, generated, map());
    lay_out_package(&standalone, rsx, generated, map());

    for (root, member) in [(&workspace, "apps/app/"), (&standalone, "")] {
        let relative = format!("{member}.telar/build-hot/home.rs");
        let absolute = root.join(&relative);
        let expected = vec![(root.join(format!("{member}src/home.rsx")), 2)];
        for file in [relative.as_str(), absolute.to_str().unwrap()] {
            let report = collect(message_in(file, 2).as_bytes(), root);
            assert_eq!(places(&report), expected, "{file}");
        }
    }
    std::fs::remove_dir_all(&workspace).ok();
    std::fs::remove_dir_all(&standalone).ok();
}

/// A hand-written file rustc names relatively is read from the workspace root too, so the app's report quotes its lines whichever directory the build was started in.
#[test]
fn a_hand_written_error_is_quoted_from_the_workspace_root() {
    let root = std::env::temp_dir().join(format!("telar_diag_hand_{}", std::process::id()));
    std::fs::create_dir_all(root.join("apps/app/src")).unwrap();
    std::fs::write(root.join("apps/app/src/state.rs"), "fn a() {}\nfn b() {}\n").unwrap();

    let report = collect(message_in("apps/app/src/state.rs", 2).as_bytes(), &root).build_report();

    let [error] = report.errors.as_slice() else {
        panic!("one error: {report:?}");
    };
    let excerpt = error.excerpt.as_ref().expect("the lines around it");
    assert_eq!(excerpt.lines, ["fn a() {}", "fn b() {}"]);
    std::fs::remove_dir_all(&root).ok();
}

fn message_line(root: &Path, level: &str, message: &str, line: u64) -> String {
    message_span(root, level, message, line, None)
}

/// `bytes` is what rustc puts in every real span; `None` stands for the spans that arrive without one, which fall back to the line.
fn message_span(
    root: &Path,
    level: &str,
    message: &str,
    line: u64,
    bytes: Option<(u32, u32)>,
) -> String {
    let mut span = serde_json::json!({
        "file_name": root.join(".telar/build-hot/home.rs").to_str().unwrap(),
        "line_start": line,
        "is_primary": true,
    });
    if let Some((start, end)) = bytes {
        span["byte_start"] = start.into();
        span["byte_end"] = end.into();
    }
    serde_json::json!({
        "reason": "compiler-message",
        "message": {
            "level": level,
            "message": message,
            "rendered": format!("{level}: {message}\n --> {}/.telar/build-hot/home.rs:{line}\n", root.display()),
            "spans": [span],
        },
    })
    .to_string()
}

/// The whole point. A type error in a `.rsx` used to be reported against `.telar/build-hot/….rs:LINE` — a file the author never opened, at a line they never typed — for the entire length of a `cargo telar dev` session, while the mapping that fixes it sat in a command almost nobody runs.
#[test]
fn a_type_error_is_reported_against_the_rsx_line_not_the_generated_one() {
    let root = fake_package(
        "err",
        "[logic]\nlet n = signal(0);\n\n[view]\ntext \"{n}\"\n",
        "1\n2\n3\n4\n5\n    let n = signal(0);\n",
        SourceMap::new(vec![None, None, None, None, None, Some(1)], vec![]),
    );
    let report = collect(
        message_line(&root, "error", "mismatched types", 6).as_bytes(),
        &root,
    );
    let text = report.render(false);

    assert!(text.contains("error: mismatched types"), "{text}");
    assert!(points_at(&text, "src/home.rsx:2"), "{text}");
    assert!(
        text.contains("let n = signal(0);"),
        "the frame quotes the line the author wrote:\n{text}"
    );
    assert!(
        !text.contains(".telar"),
        "and nothing points into the build directory:\n{text}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// Warnings used to be captured into a `String` that only the failure path ever read, so a whole development session could pass without one ever reaching the terminal. They travel the same route as errors now, which is what makes them visible on the builds that succeed.
#[test]
fn a_warning_is_not_silently_swallowed() {
    let root = fake_package(
        "warn",
        "[logic]\nlet unused = 1;\n\n[view]\ncolumn\n",
        "boilerplate\n    let unused = 1;\n",
        SourceMap::new(vec![None, Some(1)], vec![]),
    );
    let report = collect(
        message_line(&root, "warning", "unused variable: `unused`", 2).as_bytes(),
        &root,
    );

    assert!(
        report.has_diagnostics(),
        "a warning must reach the report, not be swallowed"
    );
    assert!(!report.has_errors(), "a warning does not fail the build");
    let text = report.render(false);
    assert!(text.contains("warning: unused variable"), "{text}");
    assert!(points_at(&text, "src/home.rsx:2"), "{text}");
    std::fs::remove_dir_all(&root).ok();
}

/// A diagnostic about hand-written Rust keeps rustc's own rendering, which is already pointing at a file the author can open.
#[test]
fn a_diagnostic_about_hand_written_rust_is_passed_through_untouched() {
    let message = serde_json::json!({
        "reason": "compiler-message",
        "message": {
            "level": "error",
            "message": "cannot find value `x`",
            "rendered": "error: cannot find value `x`\n --> src/state.rs:9\n",
            "spans": [{ "file_name": "src/state.rs", "line_start": 9, "is_primary": true }],
        },
    })
    .to_string();
    let text = collect(message.as_bytes(), Path::new(WORKSPACE)).render(false);
    assert_eq!(text, "error: cannot find value `x`\n --> src/state.rs:9\n");
}

/// A `.rsx` that cannot be read still reports the diagnostic — losing the quoted line is a worse frame, not a lost error.
#[test]
fn a_missing_source_file_still_reports_the_diagnostic() {
    let report = Report {
        projected: vec![Projected {
            source: PathBuf::from("/nowhere/home.rsx"),
            line: 4,
            underline: None,
            level: "error".to_string(),
            message: "mismatched types".to_string(),
            notes: vec![],
        }],
        passthrough: vec![],
        hand_written: vec![],
        artifacts: vec![],
    };
    let text = report.render(false);
    assert!(text.contains("error: mismatched types"), "{text}");
    assert!(text.contains("/nowhere/home.rsx:4"), "{text}");
}

/// A `[logic]` line is transpiled 1:1 under a fixed indent, so rustc's columns come back by subtracting it — and the frame can point at the identifier rather than at the line it happens to sit on.
#[test]
fn a_logic_error_underlines_the_columns_rustc_gave_it() {
    let generated = "fn home() {\n    let count = signal(0);\n}\n";
    let at = generated.find("count").unwrap() as u32;
    let root = fake_package(
        "cols",
        "[logic]\nlet count = signal(0);\n\n[view]\ncolumn\n",
        generated,
        SourceMap::new(vec![None, Some(1), None], vec![]),
    );

    let text = collect(
        message_span(&root, "error", "mismatched types", 2, Some((at, at + 5))).as_bytes(),
        &root,
    )
    .render(false);

    assert!(points_at(&text, "src/home.rsx:2"), "{text}");
    assert!(
        text.contains("    ^^^^^"),
        "the carets sit under `count`, four columns in:\n{text}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// The app is told an error in a `.rsx` where it is in the `.rsx`: its line, the columns of what it is about counted from 1, the lines around it as the file reads, and what rustc added under it.
#[test]
fn the_app_s_report_places_an_rsx_error_in_the_rsx() {
    let generated = "fn home() {\n    let count = signal(0);\n}\n";
    let at = generated.find("count").unwrap() as u32;
    let root = fake_package(
        "report",
        "[logic]\nlet count = signal(0);\n\n[view]\ncolumn\n",
        generated,
        SourceMap::new(vec![None, Some(1), None], vec![]),
    );
    let mut message: serde_json::Value = serde_json::from_str(&message_span(
        &root,
        "error",
        "mismatched types",
        2,
        Some((at, at + 5)),
    ))
    .unwrap();
    message["message"]["children"] =
        serde_json::json!([{ "level": "help", "message": "consider borrowing here" }]);

    let report = collect(message.to_string().as_bytes(), &root).build_report();

    let [error] = report.errors.as_slice() else {
        panic!("one error: {report:?}");
    };
    let at = error.at.as_ref().expect("a place");
    assert!(points_at(&at.file, "src/home.rsx"), "{at:?}");
    assert_eq!((at.line, at.columns.clone()), (2, Some(5..10)));
    let excerpt = error.excerpt.as_ref().expect("the lines around it");
    assert_eq!(excerpt.first_line, 1);
    assert_eq!(excerpt.lines[1], "let count = signal(0);");
    assert_eq!(error.notes[0].kind, NoteKind::Help);
    assert!(report.text.contains("mismatched types"), "{}", report.text);
    std::fs::remove_dir_all(&root).ok();
}

/// A package refused before its modules are wired has every name it reaches through them unresolved too, and one refusal per placement macro: the first says all there is to do, and another package's errors stand.
#[test]
fn a_package_that_wired_nothing_is_reported_by_its_first_error_alone() {
    let message = |package: &str, text: &str| {
        serde_json::json!({
            "reason": "compiler-message",
            "package_id": package,
            "message": {
                "level": "error",
                "message": text,
                "rendered": format!("error: {text}\n"),
                "spans": [],
            },
        })
        .to_string()
    };
    let refused = format!("rsx: `kit` has no transpiled `.rsx`.\n{NOTHING_WIRED}");
    let stream = [
        message("kit", &refused),
        message("kit", &refused),
        message("kit", "unresolved import `badge`"),
        message("app", "mismatched types"),
    ]
    .join("\n");

    let text = collect(stream.as_bytes(), Path::new(WORKSPACE)).render(false);

    assert_eq!(text.matches("no transpiled `.rsx`").count(), 1, "{text}");
    assert!(!text.contains("unresolved import"), "{text}");
    assert!(text.contains("mismatched types"), "{text}");
}

/// A view that does not parse leaves rustc nothing to point at but the macro that wires the package, so the app's report opens the view, at the line it broke.
#[test]
fn a_view_that_does_not_parse_is_reported_at_the_line_it_broke() {
    let broken = "[view]\ncol\n    text \"oops\n";
    let root = fake_package("unparsed", broken, "", SourceMap::default());
    let sources = root.join("src");
    let writer = telar_project::ArtifactWriter::for_this_build("test", "0.0.0");
    let refused = telar_transpiler::transpile_package(&telar_transpiler::PackageOptions {
        src_dir: &sources,
        theme_type: None,
        assets: None,
        prelude: &[],
        library: false,
        flavor: telar_project::BuildFlavor::Hot,
    })
    .expect_err("it does not parse")
    .to_build_failure(&sources, &writer);
    telar_project::write_build_failure(&root, telar_project::BuildFlavor::Hot, &refused).unwrap();
    let said: Vec<&str> = refused
        .refused
        .iter()
        .map(|one| one.message.as_str())
        .collect();
    let message = format!("rsx: {}\n{NOTHING_WIRED}", said.join("\n"));
    let stream = serde_json::json!({
        "reason": "compiler-message",
        "package_id": "app",
        "manifest_path": root.join("Cargo.toml"),
        "message": {
            "level": "error",
            "message": message,
            "rendered": format!("error: {message}\n --> src/lib.rs:1:1\n"),
            "spans": [{
                "file_name": "src/lib.rs",
                "line_start": 1,
                "line_end": 1,
                "column_start": 1,
                "column_end": 20,
                "is_primary": true,
            }],
        },
    })
    .to_string();

    let report = collect(stream.as_bytes(), &root).build_report();

    let [error] = report.errors.as_slice() else {
        panic!("one error: {report:?}");
    };
    let at = error.at.as_ref().expect("a place");
    assert!(points_at(&at.file, "src/home.rsx"), "{report:?}");
    assert_eq!(at.line, 3, "{report:?}");
    let excerpt = error.excerpt.as_ref().expect("the lines around it");
    assert!(excerpt.lines.iter().any(|line| line.contains("oops")));
    assert!(!report.text.contains("lib.rs"), "{}", report.text);
    std::fs::remove_dir_all(&root).ok();
}

/// An error in hand-written Rust is placed where rustc placed it, in its columns, and a warning is not one of the app's errors.
#[test]
fn the_app_s_report_places_a_hand_written_error_where_rustc_did() {
    let message = |level: &str| {
        serde_json::json!({
            "reason": "compiler-message",
            "message": {
                "level": level,
                "message": "cannot find value `x`",
                "rendered": "error: cannot find value `x`\n --> src/state.rs:9\n",
                "spans": [{
                    "file_name": "src/state.rs",
                    "line_start": 9,
                    "line_end": 9,
                    "column_start": 5,
                    "column_end": 6,
                    "is_primary": true,
                }],
            },
        })
        .to_string()
    };
    let stream = format!("{}\n{}", message("error"), message("warning"));

    let report = collect(stream.as_bytes(), Path::new(WORKSPACE)).build_report();

    let [error] = report.errors.as_slice() else {
        panic!("one error: {report:?}");
    };
    let at = error.at.as_ref().expect("a place");
    let state = Path::new(WORKSPACE).join("src/state.rs");
    assert_eq!(
        (at.file.as_str(), at.line, at.columns.clone()),
        (state.display().to_string().as_str(), 9, Some(5..6))
    );
    assert_eq!(error.excerpt, None, "a file that is not there has no lines");
}

/// The case that was unreachable until the expression spans reached the sidecar: a verbatim `[view]` fragment is the same bytes in both files, so an error inside it underlines exactly it. With only the line map on disk, the CLI could say nothing narrower than the whole `text "{…}"` line.
#[test]
fn a_verbatim_view_expression_is_underlined_exactly() {
    let rsx = "[view]\ncolumn\n    text \"{missing}\"\n";
    let generated = "fn home() {\n    text(format!(\"{}\", missing))\n}\n";
    let gen_at = generated.find("missing").unwrap() as u32;
    let root = fake_package(
        "verbatim",
        rsx,
        generated,
        SourceMap::new(
            vec![None, Some(2), None],
            vec![telar_transpiler::ExprSpan {
                rsx_start: rsx.find("missing").unwrap() as u32,
                len: 7,
                gen_start: gen_at,
            }],
        ),
    );

    let text = collect(
        message_span(
            &root,
            "error",
            "cannot find value `missing`",
            2,
            Some((gen_at, gen_at + 7)),
        )
        .as_bytes(),
        &root,
    )
    .render(false);

    assert!(points_at(&text, "src/home.rsx:3"), "{text}");
    assert!(
        text.contains(&format!("{}^^^^^^^", " ".repeat(11))),
        "the carets sit under `missing`, past `    text \"{{`:\n{text}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// And the case that has to stay wide. A `[view]` line the transpiler rewrote into something else has no column correspondence, so underlining *something* would point at text unrelated to the error.
#[test]
fn a_rewritten_view_line_is_not_underlined_at_all() {
    let generated = "fn home() {\n    Text::new(\"hi\")\n}\n";
    let at = generated.find("Text").unwrap() as u32;
    let root = fake_package(
        "wide",
        "[logic]\nlet x = 1;\n\n[view]\ntext \"hi\"\n",
        generated,
        SourceMap::new(vec![None, Some(4), None], vec![]),
    );

    let text = collect(
        message_span(&root, "error", "no method `new`", 2, Some((at, at + 4))).as_bytes(),
        &root,
    )
    .render(false);

    assert!(points_at(&text, "src/home.rsx:5"), "{text}");
    assert!(
        !text.contains('^'),
        "nothing is underlined when the columns mean nothing:\n{text}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// A package as `cargo telar` leaves one after a hot build: its manifests, the `.rsx`, and the transpiler's real output and map for it — so the fixtures below point at the Rust the emitter actually writes.
fn transpiled_package(tag: &str, cargo: &str, telar: &str, rsx: &str) -> (PathBuf, String) {
    let root = std::env::temp_dir().join(format!("telar_diag_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("Cargo.toml"), cargo).unwrap();
    std::fs::write(root.join("telar.toml"), telar).unwrap();
    let prelude = telar_project::resolve_prelude(&root).unwrap();
    let out = telar_transpiler::transpile_buffer(
        &root.join("src/home.rsx"),
        rsx,
        &telar_transpiler::PackageOptions {
            src_dir: &root.join("src"),
            theme_type: None,
            assets: None,
            prelude: &prelude,
            library: false,
            flavor: telar_project::BuildFlavor::Plain,
        },
    )
    .unwrap();
    let package = fake_package(
        tag,
        rsx,
        &out.rust_code,
        SourceMap::new(out.source_map, out.expr_spans),
    );
    assert_eq!(package, root);
    (root, out.rust_code)
}

/// One rustc `compiler-message`, shaped as rustc 1.99 writes it, whose primary span covers the first `needle` in the generated file — without a trailing `(` or `)`, which only picks the call, or the component a call inside children hands its sink, out of the names around it.
fn rustc_error(
    root: &Path,
    generated: &str,
    code: &str,
    message: &str,
    needle: &str,
    children: serde_json::Value,
) -> String {
    let start = generated
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in:\n{generated}"));
    let end = start + needle.trim_end_matches(['(', ')']).len();
    rustc_error_at(root, generated, code, message, start..end, children)
}

/// One rustc `compiler-message`, shaped as [`rustc_error`] shapes one, whose primary span covers `span` of the generated file.
fn rustc_error_at(
    root: &Path,
    generated: &str,
    code: &str,
    message: &str,
    span: std::ops::Range<usize>,
    children: serde_json::Value,
) -> String {
    let line = generated[..span.start].matches('\n').count() + 1;
    serde_json::json!({
        "reason": "compiler-message",
        "message": {
            "level": "error",
            "message": message,
            "code": { "code": code, "explanation": null },
            "rendered": format!("error[{code}]: {message}\n --> .telar/build-hot/home.rs:{line}\n"),
            "spans": [{
                "file_name": root.join(".telar/build-hot/home.rs").to_str().unwrap(),
                "byte_start": span.start,
                "byte_end": span.end,
                "line_start": line,
                "is_primary": true,
            }],
            "children": children,
        },
    })
    .to_string()
}

/// A help child carrying rustc's one suggested replacement.
fn suggestion(message: &str, replacement: &str) -> serde_json::Value {
    serde_json::json!({
        "level": "help",
        "message": message,
        "spans": [{ "suggested_replacement": replacement, "is_primary": true }],
        "children": [],
    })
}

/// The `could refer to … imported here` note rustc hangs off an E0659, underlining the glob import `path::*` on its line.
fn glob_note(message: &str, path: &str) -> serde_json::Value {
    let line = format!("#[allow(unused_imports)] use {path}::*;");
    let at = line.find(&format!("{path}::*")).unwrap() + 1;
    serde_json::json!({
        "level": "note",
        "message": message,
        "spans": [{
            "is_primary": true,
            "text": [{
                "text": line,
                "highlight_start": at,
                "highlight_end": at + path.len() + 3,
            }],
        }],
        "children": [],
    })
}

const DEPENDS_ON_COMPONENTS: &str =
    "[package]\nname = \"app\"\n\n[dependencies]\ntelar = \"0.2\"\ntelar-components = \"0.2\"\n";

/// An unknown tag reaches rustc as two unresolved names, the function and its `Props`, in a file the author never wrote. It is one mistake in the markup, so it is one error there, said in the markup's terms and underlining the tag.
#[test]
fn an_unknown_tag_is_one_error_on_the_tag() {
    let (root, generated) = transpiled_package(
        "unknown_tag",
        DEPENDS_ON_COMPONENTS,
        "[telar]\nprelude = [\"telar-components\"]\n",
        "[view]\ncolumn\n    buton label:\"Go\"\n",
    );
    let stream = [
        rustc_error(
            &root,
            &generated,
            "E0433",
            "cannot find type `ButonProps` in this scope",
            "ButonProps",
            serde_json::json!([suggestion(
                "a struct with a similar name exists",
                "ButtonProps"
            )]),
        ),
        rustc_error(
            &root,
            &generated,
            "E0425",
            "cannot find value `buton` in this scope",
            "buton)",
            serde_json::json!([suggestion(
                "a function with a similar name exists",
                "button"
            )]),
        ),
    ]
    .join("\n");

    let text = collect(stream.as_bytes(), &root).render(false);
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(
        text.matches("unknown tag").count(),
        1,
        "two rustc errors, one mistake:\n{text}"
    );
    assert!(
        text.contains("error: unknown tag `buton`: not a built-in, not a `.rsx` in this package, and not exported by any `[telar] prelude` entry (`telar_components`)"),
        "{text}"
    );
    assert!(points_at(&text, "src/home.rsx:3"), "{text}");
    assert!(
        text.contains("\n  |     ^^^^^\n"),
        "the tag is underlined:\n{text}"
    );
    assert!(
        text.contains("help: a function with a similar name exists: `button`"),
        "{text}"
    );
    assert!(
        !text.contains("ButtonProps") && !text.contains(".telar") && !text.contains("cannot find"),
        "nothing about the Rust the tag became:\n{text}"
    );
}

/// A text attribute on a component call reaches rustc as a word the shared vocabulary lacks or as a setter the props lack, neither of which the author wrote.
#[test]
fn a_text_attribute_on_a_component_call_says_where_it_goes() {
    let (root, generated) = transpiled_package(
        "text_attribute",
        DEPENDS_ON_COMPONENTS,
        "[telar]\nprelude = [\"telar-components\"]\n",
        "[view]\ncol\n    button label:\"Go\" font_size:small\n    button label:\"Stop\" font_weight:medium\n",
    );
    let stream = [
        rustc_error(
            &root,
            &generated,
            "E0599",
            "no method named `font_size` found for struct `ButtonPropsBuilder<S0>` in the current scope",
            "font_size",
            serde_json::json!([suggestion("there is a method `size` with a similar name", "size")]),
        ),
        rustc_error(
            &root,
            &generated,
            "E0425",
            "cannot find value `small` in module `::telar::__markup::kw`",
            "small",
            serde_json::json!([]),
        ),
        rustc_error(
            &root,
            &generated,
            "E0425",
            "cannot find value `medium` in module `::telar::__markup::kw`",
            "medium",
            serde_json::json!([]),
        ),
    ]
    .join("\n");

    let text = collect(stream.as_bytes(), &root).render(false);
    std::fs::remove_dir_all(&root).ok();

    assert!(
        text.contains("error: `font_size` is an attribute of text, and `button` takes no prop of that name: set it on a box around the call"),
        "{text}"
    );
    assert!(points_at(&text, "src/home.rsx:3"), "{text}");
    assert!(
        text.contains(&format!("\n  | {}^^^^^^^^^\n", " ".repeat(22))),
        "the attribute is underlined:\n{text}"
    );
    assert!(
        text.contains("error: no prop of `button` takes the word `medium`: `font_weight` is an attribute of text"),
        "{text}"
    );
    assert!(points_at(&text, "src/home.rsx:4"), "{text}");
    assert_eq!(
        text.matches("error: ").count(),
        2,
        "a word given to a prop there is none of is one mistake:\n{text}"
    );
    assert!(
        !text.contains("PropsBuilder") && !text.contains("kw") && !text.contains("similar"),
        "nothing about the Rust the attribute became:\n{text}"
    );
}

/// Two prelude crates exporting one tag is E0659 twice — on the function and on its `Props` — pointing at glob imports the author never wrote.
#[test]
fn a_tag_two_crates_export_names_both_and_the_use_that_settles_it() {
    let (root, generated) = transpiled_package(
        "clash",
        DEPENDS_ON_COMPONENTS,
        "[telar]\nprelude = [\"telar-components\"]\n",
        "[view]\nbutton\n",
    );
    let ambiguous = |name: &str, kind: &str, needle: &str| {
        rustc_error(
            &root,
            &generated,
            "E0659",
            &format!("`{name}` is ambiguous"),
            needle,
            serde_json::json!([
                { "level": "note", "message": "ambiguous because of multiple glob imports of a name in the same module", "spans": [], "children": [] },
                glob_note(&format!("`{name}` could refer to the {kind} imported here"), "telar"),
                { "level": "help", "message": format!("consider adding an explicit import of `{name}` to disambiguate"), "spans": [], "children": [] },
                glob_note(&format!("`{name}` could also refer to the {kind} imported here"), "telar_components"),
                { "level": "help", "message": format!("consider adding an explicit import of `{name}` to disambiguate"), "spans": [], "children": [] },
            ]),
        )
    };
    let stream = [
        ambiguous("button", "function", "button("),
        ambiguous("ButtonProps", "struct", "ButtonProps"),
    ]
    .join("\n");

    let text = collect(stream.as_bytes(), &root).render(false);
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(text.matches("error:").count(), 1, "{text}");
    assert!(
        text.contains("error: tag `button` is exported by both `telar` and `telar_components`; pick one with `use telar::{button, ButtonProps};` in `[logic]`"),
        "{text}"
    );
    assert!(points_at(&text, "src/home.rsx:2"), "{text}");
    assert!(
        !text.contains("could refer to") && !text.contains("explicit import"),
        "rustc's notes point at generated imports:\n{text}"
    );
}

/// rustc refuses a call a host's content cannot hold on the sink the call is handed to, naming the call's `Props` and the hosts such a row belongs in. It is said of the tag written and the tag whose content holds it, on the tag's own line.
#[test]
fn a_call_its_holder_refuses_is_said_of_the_tag_and_its_holder() {
    let (root, generated) = transpiled_package(
        "refused_row",
        DEPENDS_ON_COMPONENTS,
        "[telar]\nprelude = [\"telar-components\"]\n",
        "[view]\nlist\n    item key:1u32 label:\"One\"\n    button label:\"Go\"\n",
    );
    let mut stream = rustc_error(
        &root,
        &generated,
        "E0277",
        "`ButtonProps` is no row of a list, a select or a menu whose rows are keyed by `u32`",
        "__m, ButtonProps",
        serde_json::json!([]),
    );
    let sink = generated.find("__m, ButtonProps").unwrap();
    stream = stream.replace(
        &format!("\"byte_end\":{}", sink + "__m, ButtonProps".len()),
        &format!("\"byte_end\":{}", sink + "__m".len()),
    );

    let text = collect(stream.as_bytes(), &root).render(false);
    std::fs::remove_dir_all(&root).ok();

    assert!(
        text.contains("error: a `button` is no row of a `list` whose rows are keyed by `u32`"),
        "{text}"
    );
    assert!(points_at(&text, "src/home.rsx:4"), "{text}");
    assert!(
        text.contains("\n  |     ^^^^^^\n"),
        "the tag is underlined:\n{text}"
    );
}

/// What rustc reports of every `compile_error!` the transpiler wrote, whatever else the file does: each is an error wherever it stands.
fn transpiler_refusals(root: &Path, generated: &str) -> String {
    const OPEN: &str = "compile_error!(\"";
    generated
        .match_indices(OPEN)
        .map(|(at, _)| {
            let message = &generated[at + OPEN.len()..];
            let message = &message[..message.find("\")").unwrap()];
            let span = at..at + OPEN.len();
            rustc_error_at(root, generated, "", message, span, serde_json::json!([])) + "\n"
        })
        .collect()
}

/// A `virtual` loop in a host that takes none, a `list`, is wrong for one reason that neither a `scroll` around it nor an empty place beside it would answer: written with no `scroll` around it, or beside a row, the host's refusal is the one error on the loop's line.
#[test]
fn a_virtual_loop_in_a_host_that_takes_none_is_one_error_however_it_stands() {
    for (tag, view, line) in [
        (
            "unscrolled_virtual",
            "list\n    for row in $rows key *row virtual row_height:20\n        item key:row label:\"Row\"\n",
            6,
        ),
        (
            "virtual_beside",
            "scroll\n    list\n        item key:0u32 label:\"First\"\n        for row in $rows key *row virtual row_height:20\n            item key:row label:\"Row\"\n",
            8,
        ),
    ] {
        let (root, generated) = transpiled_package(
            tag,
            DEPENDS_ON_COMPONENTS,
            "[telar]\nprelude = [\"telar-components\"]\n",
            &format!("[logic]\nlet rows = signal(vec![1u32]);\n\n[view]\n{view}"),
        );
        let call = generated
            .find("virtual_loop(")
            .unwrap_or_else(|| panic!("the loop is handed to its sink:\n{generated}"));
        let sink = call + generated[call..].find("__m").unwrap();
        let mut stream = transpiler_refusals(&root, &generated);
        stream.push_str(&rustc_error_at(
            &root,
            &generated,
            "E0277",
            "`RowsSink<_>` holds no `virtual` loop keyed by `u32`",
            sink..sink + "__m".len(),
            serde_json::json!([]),
        ));

        let text = collect(stream.as_bytes(), &root).render(false);
        std::fs::remove_dir_all(&root).ok();

        assert_eq!(text.matches("error: ").count(), 1, "{tag}: {text}");
        assert!(
            text.contains("error: `RowsSink<_>` holds no `virtual` loop keyed by `u32`\n"),
            "{tag}: {text}"
        );
        assert!(
            points_at(&text, &format!("src/home.rsx:{line}")),
            "{tag}: {text}"
        );
    }
}

/// A prelude crate the package does not depend on fails the glob import in every generated file. The check reads `Cargo.toml` and says so on the `telar.toml` line; rustc's copies of it land on the same line in the same words, so there is one error.
#[test]
fn a_prelude_crate_that_is_not_a_dependency_is_one_error_on_its_telar_toml_line() {
    let (root, generated) = transpiled_package(
        "undeclared",
        "[package]\nname = \"app\"\n\n[dependencies]\ntelar = \"0.2\"\n",
        "[telar]\nprelude = [\"telar-components\"]\n",
        "[view]\ntext \"hi\"\n",
    );
    let stream = rustc_error(
        &root,
        &generated,
        "E0432",
        "unresolved import `telar_components`",
        "telar_components",
        serde_json::json!([{ "level": "help", "message": "you might be missing a crate named `telar_components`", "spans": [], "children": [] }]),
    );

    let mut report = collect(stream.as_bytes(), &root);
    report.add_prelude_problems(&telar_project::prelude_problems(&root).unwrap());
    let text = report.render(false);
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(text.matches("error:").count(), 1, "{text}");
    assert!(
        text.contains("error: `[telar] prelude` entry `telar_components` names `telar_components`, which is not a dependency of `app`"),
        "{text}"
    );
    assert!(points_at(&text, "telar.toml:2"), "{text}");
    assert!(
        text.contains("\n  |            ^^^^^^^^^^^^^^^^^^\n"),
        "the entry is underlined:\n{text}"
    );
    assert!(text.contains("cargo add -p app telar-components"), "{text}");
    assert!(!text.contains(".telar/"), "{text}");
}

/// An included crate the application does not depend on is said on the `telar.toml` line, rather than as an unresolved path inside what `app!` expands to.
#[test]
fn a_previews_include_that_is_not_a_dependency_is_an_error_on_its_telar_toml_line() {
    let root = std::env::temp_dir().join(format!("telar_diag_include_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"app\"\n\n[dependencies]\ntelar = \"0.2\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("telar.toml"),
        "[telar.previews]\ninclude = [\"telar-components\"]\n",
    )
    .unwrap();

    let mut report = Report::default();
    report.add_previews_include_problems(&telar_project::previews_include_problems(&root).unwrap());
    let text = report.render(false);
    std::fs::remove_dir_all(&root).ok();

    assert!(report.has_errors(), "{text}");
    assert!(
        text.contains("error: `[telar.previews] include` entry `telar_components` is not a dependency of `app`"),
        "{text}"
    );
    assert!(points_at(&text, "telar.toml:2"), "{text}");
    assert!(text.contains("cargo add -p app telar-components"), "{text}");
}

/// A crate the package does depend on, and a path inside it that does not exist: only rustc can tell, and its answer still belongs on the key.
#[test]
fn a_prelude_path_that_does_not_resolve_is_reported_on_its_telar_toml_line() {
    let (root, generated) = transpiled_package(
        "unresolved_path",
        DEPENDS_ON_COMPONENTS,
        "[telar]\nprelude = [\"telar_components::prelud\"]\n",
        "[view]\ntext \"hi\"\n",
    );
    let stream = rustc_error(
        &root,
        &generated,
        "E0432",
        "unresolved import `telar_components::prelud`",
        "prelud::*",
        serde_json::json!([]),
    );

    let text = collect(stream.as_bytes(), &root).render(false);
    std::fs::remove_dir_all(&root).ok();

    assert!(
        text.contains("error: `[telar] prelude` entry `telar_components::prelud` does not resolve: unresolved import `telar_components::prelud`"),
        "{text}"
    );
    assert!(points_at(&text, "telar.toml:2"), "{text}");
}

/// The map `cargo telar check` projects through is the transpiler's, beside the build file; the analyzer keeps its live map in memory, so nothing else on disk is consulted.
#[test]
fn origin_reads_the_transpilers_map_beside_the_build_file() {
    let built = SourceMap::new(vec![Some(0), Some(1)], Vec::new());
    let root = fake_package("origin_map", "a\nb\n", "x\ny\n", built.clone());

    let origin = Origin::read(&root.join(".telar/build-hot/home.rs")).unwrap();

    assert_eq!(origin.map.to_json(), built.to_json());
    assert!(!root.join(".telar/live").exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// rustc speaks of the type a loop's name is held as and of the fields that type has, neither of which the author wrote.
#[test]
fn a_loops_name_used_for_its_value_is_told_how_to_read_it() {
    let (root, generated) = transpiled_package(
        "loop_value",
        "[package]\nname = \"app\"\n\n[dependencies]\ntelar = \"0.2\"\n",
        "[telar]\n",
        "[logic]\nlet todos = signal(all());\n[view]\ncol\n    for todo in $todos key todo.id\n        text \"{todo.label}\"\n",
    );
    let stream = rustc_error(
        &root,
        &generated,
        "E0609",
        "no field `label` on type `ReadSignal<Todo>`",
        "todo.label",
        serde_json::json!([{ "level": "note", "message": "available fields are: `key`" }]),
    );

    let text = collect(stream.as_bytes(), &root).render(false);
    std::fs::remove_dir_all(&root).ok();

    assert!(points_at(&text, "src/home.rsx:6"), "{text}");
    assert!(
        text.contains("help: `todo` is a reading of the item: write `$todo.label`"),
        "{text}"
    );
    assert!(!text.contains("available fields"), "{text}");
}
