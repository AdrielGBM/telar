use std::path::PathBuf;

use crate::{PackageOptions, build_index, transpile_package, write_package};
use telar_project::{
    ArtifactWriter, AssetContext, BUILD_ARTIFACT_FORMAT, BuildFlavor, BuildIndex, BuildRequest,
    PreludeEntry, StaleBuild, TelarSection, Unusable, generated_dir, read_build_index,
    write_build_index,
};

fn package(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("telar_artifact_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    root
}

fn transpile(root: &std::path::Path) -> super::BuildIndex {
    let src_dir = root.join("src");
    let files = transpile_package(&PackageOptions {
        src_dir: &src_dir,
        theme_type: Some("app::Theme"),
        assets: None,
        prelude: &[],
        library: false,
        flavor: BuildFlavor::Plain,
    })
    .unwrap();
    write_package(&files, &generated(root)).unwrap();
    let writer = ArtifactWriter::for_this_build("test", "0.0.0");
    let index = build_index(&files, &src_dir, Some("app::Theme"), &[], &writer);
    write_build_index(root, BuildFlavor::Plain, &index).unwrap();
    index
}

/// Why a build of `version` naming `theme` and declaring `prelude` cannot wire the package, or `None` when it can.
fn stale(
    root: &std::path::Path,
    theme: Option<&str>,
    prelude: &[PreludeEntry],
    version: &str,
) -> Option<StaleBuild> {
    BuildIndex::for_build(&BuildRequest {
        package_dir: root,
        flavor: BuildFlavor::Plain,
        theme,
        prelude,
        telar_version: version,
        assets: &AssetContext::load(root, &TelarSection::default(), version),
    })
    .err()
}

fn stale_as_transpiled(root: &std::path::Path) -> Option<StaleBuild> {
    stale(root, Some("app::Theme"), &[], "0.0.0")
}

fn generated(root: &std::path::Path) -> PathBuf {
    generated_dir(root, BuildFlavor::Plain)
}

/// The whole point: an artifact that still describes the sources is one the macro may wire instead of producing again.
#[test]
fn an_untouched_package_is_answered_for() {
    let root = package("fresh");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);

    assert_eq!(stale_as_transpiled(&root), None);

    let _ = std::fs::remove_dir_all(&root);
}

/// The failure this exists to prevent: markup edited after a transpile, compiled from the output of the one before it, silently.
#[test]
fn an_edited_source_is_named() {
    let root = package("edited");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"b\"\n").unwrap();

    assert_eq!(
        stale_as_transpiled(&root),
        Some(StaleBuild::SourceEdited("home.rsx".to_string()))
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A file added since has no generated Rust to wire, and one deleted since would be wired to output about to be pruned. Neither shows up as a changed hash, so the set is compared too.
#[test]
fn a_source_added_or_removed_since_is_named() {
    let root = package("set");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);

    std::fs::write(root.join("src/other.rsx"), "[view]\ntext \"b\"\n").unwrap();
    assert_eq!(
        stale_as_transpiled(&root),
        Some(StaleBuild::SourceAdded("other.rsx".to_string()))
    );

    std::fs::remove_file(root.join("src/other.rsx")).unwrap();
    std::fs::remove_file(root.join("src/home.rsx")).unwrap();
    assert_eq!(
        stale_as_transpiled(&root),
        Some(StaleBuild::SourceRemoved("home.rsx".to_string()))
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A different theme is different Rust for the same markup, so the artifact cannot answer for it.
#[test]
fn another_theme_is_not_answered_for() {
    let root = package("theme");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);

    for other in [Some("other::Theme"), None] {
        assert_eq!(
            stale(&root, other, &[], "0.0.0"),
            Some(StaleBuild::Theme {
                found: Some("app::Theme".to_string()),
                expected: other.map(str::to_string),
            })
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// Both halves of the handshake the asset artifact runs, for the same reasons.
#[test]
fn a_foreign_format_or_version_is_not_answered_for() {
    let root = package("handshake");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    let mut index = transpile(&root);

    assert_eq!(
        stale(&root, Some("app::Theme"), &[], "0.0.1"),
        Some(StaleBuild::Unusable(Unusable::TelarVersion {
            found: "0.0.0".to_string(),
            expected: "0.0.1".to_string(),
            producer: "test".to_string(),
        }))
    );

    index.format = BUILD_ARTIFACT_FORMAT + 1;
    write_build_index(&root, BuildFlavor::Plain, &index).unwrap();
    assert_eq!(
        stale(&root, Some("app::Theme"), &[], "0.0.1"),
        Some(StaleBuild::Unusable(Unusable::Format {
            found: BUILD_ARTIFACT_FORMAT + 1,
            expected: BUILD_ARTIFACT_FORMAT,
            producer: "test".to_string(),
        })),
        "the format is said first, whatever the version"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Each flavor keeps its own index beside its own directory, or the two would answer for each other's output.
#[test]
fn the_two_flavors_do_not_read_each_others_index() {
    let root = package("flavors");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);

    assert!(read_build_index(&root, BuildFlavor::Plain).is_some());
    assert!(read_build_index(&root, BuildFlavor::Hot).is_none());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_corrupt_index_is_told_apart_from_a_missing_one() {
    let root = package("corrupt");
    std::fs::create_dir_all(root.join(".telar")).unwrap();
    std::fs::write(root.join(".telar/build.json"), "{ not json").unwrap();

    assert!(matches!(
        stale_as_transpiled(&root),
        Some(StaleBuild::Unusable(Unusable::Unreadable(_)))
    ));
    std::fs::remove_file(root.join(".telar/build.json")).unwrap();
    assert_eq!(stale_as_transpiled(&root), Some(StaleBuild::Missing));

    let _ = std::fs::remove_dir_all(&root);
}

/// Output deleted by hand leaves an index that still describes the sources perfectly. Wiring it would declare a `#[path] mod` at a file that is not there, which rustc reports against generated code nobody wrote.
#[test]
fn output_deleted_since_is_not_answered_for() {
    let root = package("no_output");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);
    std::fs::remove_file(generated(&root).join("home.rs")).unwrap();

    assert_eq!(
        stale_as_transpiled(&root),
        Some(StaleBuild::OutputMissing("build/home.rs".to_string()))
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The editor mirrors an *unsaved* buffer into this same directory, so output that no longer matches what the transpile produced is output the build must not compile on the strength of a source hash that still matches.
#[test]
fn output_rewritten_since_is_not_answered_for() {
    let root = package("overwritten");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    transpile(&root);
    let output = generated(&root).join("home.rs");
    let mirrored = format!(
        "{}\n// what the editor is showing\n",
        std::fs::read_to_string(&output).unwrap()
    );
    std::fs::write(&output, mirrored).unwrap();

    assert_eq!(
        stale_as_transpiled(&root),
        Some(StaleBuild::OutputEdited("build/home.rs".to_string()))
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A different prelude imports a different set of crates into the same markup, so an artifact recorded under one cannot answer for a `telar.toml` declaring another — including one that only reorders it.
#[test]
fn another_prelude_is_not_answered_for() {
    let root = package("prelude");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    let src_dir = root.join("src");
    let prelude = [
        PreludeEntry::parse("telar-components").unwrap(),
        PreludeEntry::parse("extra::prelude").unwrap(),
    ];
    let files = transpile_package(&PackageOptions {
        src_dir: &src_dir,
        theme_type: None,
        assets: None,
        prelude: &prelude,
        library: false,
        flavor: BuildFlavor::Plain,
    })
    .unwrap();
    write_package(&files, &generated(&root)).unwrap();
    let index = build_index(
        &files,
        &src_dir,
        None,
        &prelude,
        &ArtifactWriter::for_this_build("test", "0.0.0"),
    );

    assert_eq!(index.prelude, ["telar_components", "extra::prelude"]);
    write_build_index(&root, BuildFlavor::Plain, &index).unwrap();
    let answers = |prelude: &[PreludeEntry]| match stale(&root, None, prelude, "0.0.0") {
        None => true,
        Some(StaleBuild::Prelude { .. }) => false,
        Some(other) => panic!("{other}"),
    };
    assert!(answers(&prelude));
    assert!(!answers(&[]));
    assert!(!answers(&prelude[..1]));
    assert!(!answers(&[prelude[1].clone(), prelude[0].clone()]));

    let _ = std::fs::remove_dir_all(&root);
}
