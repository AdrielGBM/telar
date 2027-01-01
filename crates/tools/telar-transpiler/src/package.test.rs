use std::path::{Path, PathBuf};

use super::{PackageError, PackageErrors, PackageOptions, transpile_package, write_package};
use telar_project::{BuildFlavor, generated_dir};

fn package(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("telar_project_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    root
}

fn options(src_dir: &std::path::Path, flavor: BuildFlavor) -> PackageOptions<'_> {
    PackageOptions {
        src_dir,
        theme_type: None,
        assets: None,
        prelude: &[],
        library: false,
        flavor,
    }
}

/// The output tree mirrors the source tree, so two components may share a basename.
#[test]
fn output_paths_mirror_the_source_tree() {
    let root = package("mirror");
    std::fs::create_dir_all(root.join("src/features")).unwrap();
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    std::fs::write(root.join("src/features/home.rsx"), "[view]\ntext \"b\"\n").unwrap();

    let src_dir = root.join("src");
    let files = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap();

    let outs: Vec<_> = files.iter().map(|f| f.rel_out.clone()).collect();
    assert!(outs.contains(&PathBuf::from("home.rs")), "{outs:?}");
    assert!(
        outs.contains(&PathBuf::from("features").join("home.rs")),
        "{outs:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The flavor is what the caller passed, not what the environment happened to hold: the same source transpiled twice differs only because the two asked for different things.
#[test]
fn the_hot_flavor_keys_signals_and_the_plain_one_does_not() {
    let root = package("flavor");
    std::fs::write(
        root.join("src/counter.rsx"),
        "[logic]\nlet count = signal(0);\n\n[view]\ntext \"{$count}\"\n",
    )
    .unwrap();

    let src_dir = root.join("src");
    let plain = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap();
    let hot = transpile_package(&options(&src_dir, BuildFlavor::Hot)).unwrap();

    assert!(
        plain[0].source.rust_code.contains("telar::signal_auto!(0)"),
        "{}",
        plain[0].source.rust_code
    );
    assert!(
        hot[0]
            .source
            .rust_code
            .contains("telar::signal_auto!(@key \"counter::count\", 0)"),
        "{}",
        hot[0].source.rust_code
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The two flavors are different Rust for one source, so they cannot share a directory.
#[test]
fn each_flavor_writes_its_own_directory() {
    let root = package("dirs");
    assert_eq!(
        generated_dir(&root, BuildFlavor::Plain),
        root.join(".telar").join("build")
    );
    assert_eq!(
        generated_dir(&root, BuildFlavor::Hot),
        root.join(".telar").join("build-hot")
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A parse error names the `.rsx` and the line, because the macro relays this text verbatim and a `compile_error!` pointing at generated Rust is what the source map exists to undo.
#[test]
fn a_parse_error_names_the_file_it_came_from() {
    let root = package("parse_error");
    std::fs::write(
        root.join("src/broken.rsx"),
        "text \"stray\"\n\n[view]\ntext \"x\"\n",
    )
    .unwrap();

    let src_dir = root.join("src");
    let err = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap_err();

    assert!(
        matches!(err.iter().next(), Some(PackageError::Parse { .. })),
        "{err:?}"
    );
    assert!(err.to_string().contains("broken.rsx"), "{err}");

    let _ = std::fs::remove_dir_all(&root);
}

/// Every written path comes back, so what a renamed or deleted `.rsx` left behind can be told from live output.
#[test]
fn writing_reports_what_it_wrote() {
    let root = package("written");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();

    let src_dir = root.join("src");
    let files = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap();
    let out_dir = generated_dir(&root, BuildFlavor::Plain);
    let written = write_package(&files, &out_dir).unwrap();

    assert_eq!(written, [out_dir.join("home.rs")].into_iter().collect());
    assert!(out_dir.join("home.rs").is_file());
    assert!(
        out_dir.join("home.rs.map").is_file(),
        "the map is what puts a diagnostic back on the .rsx line"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A dependency is always compiled from its Plain artifact, so a flavor that left previews out would keep a library's previews from every application that lists it. Every flavor emits them, and `::telar::__previews!` is what keeps them out of a build that does not ask: the component stays outside the gate, every preview item inside it.
#[test]
fn every_flavor_emits_its_previews_behind_the_gate() {
    let root = package("gated_previews");
    let src = root.join("src");
    std::fs::write(
        src.join("card.rsx"),
        "[view]\ntext \"body\"\n\n[preview \"Default\"]\ncard\n",
    )
    .unwrap();

    for flavor in BuildFlavor::ALL {
        let files = transpile_package(&options(&src, flavor)).unwrap();
        let code = &files[0].source.rust_code;
        assert_eq!(files[0].source.preview_names, ["Default"], "{flavor:?}");
        let (component, gated) = code
            .split_once("::telar::__previews! {\n")
            .unwrap_or_else(|| panic!("{flavor:?} gates its previews:\n{code}"));
        assert!(component.contains("pub fn card("), "{flavor:?}:\n{code}");
        assert!(!component.contains("preview"), "{flavor:?}:\n{code}");
        assert!(
            gated.contains("pub fn card_preview_0("),
            "{flavor:?}:\n{code}"
        );
        assert!(
            gated.contains("pub const CARD_PREVIEW_ENTRIES"),
            "{flavor:?}:\n{code}"
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}

const BROKEN_VIEW: &str = "[view]\ncol\n    text \"fine\"\n    text \"oops\n";

/// The point of carrying the path in the error: a macro or a CLI relaying it names the `.rsx` and the line, which is all the author has to go on, and one run says all there is to fix.
#[test]
fn every_refused_source_is_named_with_its_file_and_line() {
    let root = package("refused");
    std::fs::write(root.join("src/ok.rsx"), "[view]\ntext \"a\"\n").unwrap();
    std::fs::write(root.join("src/broken.rsx"), BROKEN_VIEW).unwrap();
    std::fs::write(root.join("src/worse.rsx"), "[view]\ntext \"a\" \"b\"\n").unwrap();

    let src_dir = root.join("src");
    let errors = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap_err();

    let paths: Vec<&Path> = errors.iter().map(PackageError::path).collect();
    assert_eq!(
        paths,
        [src_dir.join("broken.rsx"), src_dir.join("worse.rsx")]
    );
    let printed = errors.to_string();
    let lines: Vec<&str> = printed.lines().collect();
    let at = |file: &str, line: usize| format!("{}:{line}: ", src_dir.join(file).display());
    assert_eq!(lines.len(), 2, "{printed}");
    assert!(lines[0].starts_with(&at("broken.rsx", 4)), "{printed}");
    assert!(lines[1].starts_with(&at("worse.rsx", 2)), "{printed}");

    let _ = std::fs::remove_dir_all(&root);
}

fn writer() -> telar_project::ArtifactWriter {
    telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
}

/// What the macro reads back: the message as printed, and the hash that lets it tell a standing failure from one the author has since fixed.
#[test]
fn a_failure_record_holds_for_each_source_only_while_it_is_unchanged() {
    let root = package("record");
    std::fs::write(root.join("src/broken.rsx"), BROKEN_VIEW).unwrap();
    std::fs::write(root.join("src/worse.rsx"), "[view]\ntext \"a\" \"b\"\n").unwrap();
    let src_dir = root.join("src");

    let errors = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap_err();
    let failure = errors.to_build_failure(&src_dir, &writer());
    let standing = |src_dir: &Path| -> Vec<String> {
        failure
            .standing(src_dir)
            .iter()
            .map(|refusal| refusal.message.clone())
            .collect()
    };
    let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert_eq!(standing(&src_dir), messages);

    std::fs::write(root.join("src/broken.rsx"), "[view]\ntext \"fixed\"\n").unwrap();
    assert_eq!(standing(&src_dir), messages[1..]);

    let _ = std::fs::remove_dir_all(&root);
}

/// No edit under `src/` can be seen to fix a failure in a file outside it, so the record keeps saying why the build fails.
#[test]
fn a_failure_outside_the_sources_names_no_source_and_always_applies() {
    let src_dir = Path::new("/pkg/src");
    let errors = PackageErrors(vec![PackageError::Read {
        path: PathBuf::from("/elsewhere/shared.rsx"),
        source: std::io::Error::from(std::io::ErrorKind::NotFound),
    }]);

    let failure = errors.to_build_failure(src_dir, &writer());

    assert_eq!(failure.refused[0].source, None);
    assert_eq!(failure.standing(src_dir).len(), 1);
}

/// A failure that outlives its cause would be the macro blaming a file for an error it no longer has.
#[test]
fn a_recorded_failure_is_forgotten_when_cleared() {
    let root = package("clear");
    let failure = telar_project::BuildFailure::new(
        &writer(),
        vec![telar_project::Refusal {
            source: Some(telar_project::FailedSource {
                path: "a.rsx".to_string(),
                hash: Some("h".to_string()),
                broke: None,
            }),
            message: "boom".to_string(),
        }],
    );
    telar_project::write_build_failure(&root, BuildFlavor::Plain, &failure).unwrap();
    assert_eq!(
        telar_project::read_build_failure(&root, BuildFlavor::Plain),
        Some(failure)
    );
    assert_eq!(
        telar_project::read_build_failure(&root, BuildFlavor::Hot),
        None
    );

    telar_project::clear_build_failure(&root, BuildFlavor::Plain);
    assert_eq!(
        telar_project::read_build_failure(&root, BuildFlavor::Plain),
        None
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Each prelude entry is glob-imported between `telar`'s glob and the crate's own, in the order declared, and an explicit `use` from `[logic]` still lands after all three — where it shadows any of them.
#[test]
fn the_prelude_is_imported_between_telar_and_the_crate() {
    let root = package("prelude");
    std::fs::write(
        root.join("src/home.rsx"),
        "[logic]\nuse other::button;\n\n[view]\nbutton\n",
    )
    .unwrap();
    let prelude = [
        telar_project::PreludeEntry::parse("telar-components").unwrap(),
        telar_project::PreludeEntry::parse("my_plugin::prelude").unwrap(),
    ];
    let src_dir = root.join("src");
    let files = transpile_package(&PackageOptions {
        prelude: &prelude,
        library: false,
        ..options(&src_dir, BuildFlavor::Plain)
    })
    .unwrap();
    let code = &files[0].source.rust_code;

    let header: Vec<&str> = code
        .lines()
        .filter(|line| line.contains(" use ") && !line.contains("__markup"))
        .collect();
    assert_eq!(
        header,
        [
            "#[allow(unused_imports)] use telar::*;",
            "#[allow(unused_imports)] use telar_components::*;",
            "#[allow(unused_imports)] use my_plugin::prelude::*;",
            "#[allow(unused_imports)] use crate::*;",
            "#[allow(unused_imports)] use other::button;",
        ],
        "{code}"
    );
    let map = &files[0].source.source_map;
    let line_of = |needle: &str| code.lines().position(|line| line.contains(needle)).unwrap();
    assert_eq!(map[line_of("use telar_components::*")], None);
    assert_eq!(map[line_of("use other::button")], Some(1));

    let _ = std::fs::remove_dir_all(&root);
}

/// The editor's mirror and the package walk are one code path, so a buffer transpiled in memory is byte-identical to the same text transpiled from disk — prelude included.
#[test]
fn a_buffer_transpiles_as_the_saved_file_would() {
    let root = package("buffer");
    let source = "[view]\ntext \"a\"\n";
    let rsx = root.join("src/home.rsx");
    std::fs::write(&rsx, source).unwrap();
    let prelude = [telar_project::PreludeEntry::parse("telar-components").unwrap()];
    let src_dir = root.join("src");
    let options = PackageOptions {
        prelude: &prelude,
        library: false,
        ..options(&src_dir, BuildFlavor::Plain)
    };

    let walked = transpile_package(&options).unwrap();
    let buffered = super::transpile_buffer(&rsx, source, &options).unwrap();
    assert_eq!(walked[0].source.rust_code, buffered.rust_code);
    assert!(buffered.rust_code.contains("use telar_components::*;"));

    let _ = std::fs::remove_dir_all(&root);
}

/// A preview file previews the component beside it, in a module of its own: its previews are named after that component, its `[logic]` and its `[style]` exist for them alone, and all of it sits behind the gate.
#[test]
fn a_preview_file_emits_the_previews_of_the_component_beside_it() {
    let root = package("preview_file");
    let src = root.join("src");
    std::fs::write(src.join("card.rsx"), "[view]\ntext \"body\"\n").unwrap();
    std::fs::write(
        src.join("card.preview.rsx"),
        "[logic]\nuse crate::card::*;\n\nfn framed(children: Children) -> Result<Box<dyn LayoutItem>, LayoutError> {\n    card(CardProps::props().children(children).build())\n}\n\n[style]\n@quiet\n    fill: #202020\n\n[previews \"Cards/Card\"]\nA card.\n\n[preview \"Default\" signals(title:\"Hi\") decorator:framed]\ncard\n\n[play]\ncanvas.expect_text(\"Hi\")?;\n",
    )
    .unwrap();

    let files = transpile_package(&options(&src, BuildFlavor::Plain)).unwrap();
    let previews = files
        .iter()
        .find(|file| file.rel_out == std::path::Path::new("card.preview.rs"))
        .expect("the preview file is transpiled");
    let code = &previews.source.rust_code;
    assert_eq!(previews.source.preview_names, ["Default"]);
    let (header, gated) = code
        .split_once("::telar::__previews! {\n")
        .expect("everything it holds is gated");
    assert!(header.contains("use crate::*;"), "{code}");
    assert!(
        gated.contains("#[allow(unused_imports)] use crate::card::*;"),
        "{code}"
    );
    assert!(gated.contains("fn framed(children: Children)"), "{code}");
    assert!(gated.contains("pub fn card_preview_0("), "{code}");
    assert!(gated.contains("pub const CARD_PREVIEW_ENTRIES"), "{code}");
    assert!(
        gated.contains("concat!(env!(\"CARGO_CRATE_NAME\"), \"--card--default\"), \"card\""),
        "{code}"
    );
    assert!(gated.contains(".title(\"Cards/Card\")"), "{code}");
    assert!(gated.contains(".decorator(framed)"), "{code}");
    assert!(
        gated.contains(".props(<CardProps as ::telar::preview::HasPropsSchema>::schema)"),
        "{code}"
    );
    assert!(gated.contains("/src/card.preview.rsx\")"), "{code}");
    assert!(syn::parse_file(code).is_ok(), "{code}");
    let framed = code
        .lines()
        .position(|line| line.contains("fn framed"))
        .unwrap();
    assert_eq!(
        previews.source.source_map[framed],
        Some(3),
        "the logic maps back to its line"
    );

    std::fs::write(src.join("card.preview.rsx"), "[view]\ncol\n").unwrap();
    let error = transpile_package(&options(&src, BuildFlavor::Plain)).unwrap_err();
    assert!(error.to_string().contains("no `[view]`"), "{error}");

    let _ = std::fs::remove_dir_all(&root);
}

/// A class another module makes `pub` is written onto the elements of the file that imports it, as one of its own would be; a buffer being typed resolves its imports the same way.
#[test]
fn an_imported_class_styles_the_importer() {
    let root = package("style_import");
    std::fs::create_dir_all(root.join("src/panels")).unwrap();
    std::fs::write(
        root.join("src/styles.rsx"),
        "[style]\npub @mono\n    font_family: monospace\n\npub @line\n    gap: 8\n    stroke: #000\n",
    )
    .unwrap();
    let row = "[style]\nuse crate::styles::{mono, line as rule};\n[view]\nrow @rule align:center\n    text @mono \"x\"\n";
    std::fs::write(root.join("src/panels/row.rsx"), row).unwrap();

    let src_dir = root.join("src");
    let files = transpile_package(&options(&src_dir, BuildFlavor::Plain)).unwrap();
    let code = |name: &str| {
        files
            .iter()
            .find(|f| f.rel_out.ends_with(name))
            .map(|f| f.source.rust_code.clone())
            .unwrap()
    };
    let row_code = code("row.rs");
    assert!(!row_code.contains("compile_error!"), "{row_code}");
    assert!(
        row_code.contains(
            "LayoutStyle::new().flex_row().gap(8.0).align(AlignItems::CENTER).bordered()"
        ),
        "{row_code}"
    );
    assert!(
        row_code.contains(".with_font_family(FontFamily::Monospace)"),
        "{row_code}"
    );
    assert!(
        !code("styles.rs").contains("pub fn styles("),
        "a module of classes is no component"
    );

    let typed = super::transpile_buffer(
        &root.join("src/panels/row.rsx"),
        &row.replace("line as rule", "line as rule, missing"),
        &options(&src_dir, BuildFlavor::Plain),
    )
    .unwrap();
    assert!(
        typed.rust_code.contains("declares no class `@missing`"),
        "{}",
        typed.rust_code
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Rust source is UTF-8, so a file whose name is not has no component to be generated as.
#[test]
fn a_file_named_not_in_utf8_is_refused_naming_it() {
    let src_dir = Path::new("/pkg/src");
    let rsx = src_dir.join(crate::test_support::non_utf8_name(".rsx"));

    let error =
        crate::transpile_buffer(&rsx, "[view]\ncol\n", &options(src_dir, BuildFlavor::Plain))
            .unwrap_err();

    assert!(
        matches!(&error, crate::TranspileError::Unnamed(unnamed) if unnamed.path == rsx),
        "{error}"
    );
}
