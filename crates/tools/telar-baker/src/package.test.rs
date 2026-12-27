use super::*;
use crate::problem::Severity;
use std::path::PathBuf;

const ICON_SVG: &[u8] = include_bytes!("../fixtures/icon.svg");
const DOT_PNG: &[u8] = include_bytes!("../fixtures/dot.png");

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("telar_baker_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn init_expr_round_trips_a_real_baked_entry() {
    let expected = crate::baker_for(AssetKind::Svg).bake(ICON_SVG).unwrap();
    let baked = BakedAsset {
        kind: AssetKind::Svg,
        path: "badge.svg".to_string(),
        content: ICON_SVG.to_vec(),
        init_expr: expected.clone(),
        monochrome: false,
    };
    let generated = telar_project::generate_assets(
        std::slice::from_ref(&baked),
        &telar_project::ArtifactWriter::for_this_build("p", "1.0.0"),
    )
    .unwrap();
    let static_name = telar_project::static_name_for_path("badge.svg");

    assert_eq!(
        telar_project::baked_init_expr(&generated.source, &static_name).as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn init_expr_is_none_for_a_static_the_source_never_declared() {
    assert!(
        telar_project::baked_init_expr("", "ASSET_MISSING").is_none(),
        "a static the source never declared has no initializer"
    );
}

#[test]
fn collects_static_refs_including_previews_and_skips_dynamic_or_empty_ones() {
    let src = "[view]\ncol\n    \
               svg src:\"badge.svg\"\n    \
               image src:$dynamic\n    \
               image src:\"\"\n\
               [preview \"demo\"]\ncol\n    image src:\"dot.png\"\n";
    let doc = telar_parser::parse(src).unwrap();
    let uses = asset_uses(&doc);
    let paths: Vec<_> = uses
        .iter()
        .map(|found| (found.kind, found.path.as_str()))
        .collect();
    assert_eq!(
        paths,
        vec![(AssetKind::Svg, "badge.svg"), (AssetKind::Image, "dot.png")]
    );
}

#[test]
fn bakes_only_the_assets_a_document_actually_references() {
    let root = temp_dir("bake_pkg");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/badge.svg"), ICON_SVG).unwrap();
    std::fs::write(root.join("assets/dot.png"), DOT_PNG).unwrap();
    std::fs::write(root.join("assets/unused.svg"), ICON_SVG).unwrap();
    std::fs::write(
        root.join("src/view.rsx"),
        "[view]\ncol\n    svg src:\"badge.svg\"\n    image src:\"dot.png\"\n",
    )
    .unwrap();

    let report = bake_package(
        &root,
        &telar_project::ArtifactWriter::for_this_build("test-producer", "9.9.9"),
    )
    .expect("the package has .rsx");
    assert_eq!(report.baked, 2);
    assert!(report.changed, "a first bake is always a change");
    assert_eq!(
        report.problems.warnings().count(),
        0,
        "{:?}",
        report.problems
    );

    let index = telar_project::read_index(&root.join(".telar"))
        .unwrap()
        .expect("a package with references bakes an index");
    assert_eq!(index.producer, "test-producer");
    assert_eq!(index.telar_version, "9.9.9");
    let mut paths: Vec<_> = index.entries.iter().map(|e| e.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, vec!["badge.svg", "dot.png"]);

    let source = std::fs::read_to_string(root.join(".telar/assets.rs")).unwrap();
    assert!(source.contains("SvgData"), "{source}");
    assert!(source.contains("ImageData"), "{source}");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_asset_file_is_an_error_naming_the_reference_and_its_expected_path() {
    let root = temp_dir("bake_missing");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(
        root.join("src/view.rsx"),
        "[view]\ncol\n    image src:\"missing.png\"\n",
    )
    .unwrap();

    let report = bake_package(
        &root,
        &telar_project::ArtifactWriter::for_this_build("p", "1.0.0"),
    )
    .expect("the package has .rsx");
    assert_eq!(report.baked, 0);
    assert_eq!(
        report.problems.warnings().count(),
        0,
        "{:?}",
        report.problems
    );
    let [problem] = report.problems.as_slice() else {
        panic!("one problem expected: {:?}", report.problems);
    };
    let ProblemKind::AssetMissing { asset, .. } = &problem.kind else {
        panic!("a missing asset expected: {problem:?}");
    };
    assert_eq!(asset.path, "missing.png");
    assert_eq!(asset.kind, AssetKind::Image);
    assert_eq!(problem.file, root.join("assets").join("missing.png"));
    assert_eq!(problem.severity(), Severity::Error);

    let index = telar_project::read_index(&root.join(".telar")).unwrap();
    assert!(
        index.is_none_or(|i| i.entries.is_empty()),
        "a missing file leaves no entry behind"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_package_with_no_rsx_is_left_untouched() {
    let root = temp_dir("bake_no_rsx");
    std::fs::create_dir_all(&root).unwrap();

    assert!(
        bake_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("p", "1.0.0")
        )
        .is_none(),
        "a package with no .rsx has nothing to bake"
    );
    assert!(
        !root.join(".telar").exists(),
        "so it must not even create the output directory"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_asset_that_does_not_decode_is_an_error_naming_it_while_the_rest_still_bake() {
    let root = temp_dir("bake_undecodable");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/badge.svg"), ICON_SVG).unwrap();
    std::fs::write(root.join("assets/broken.png"), b"not a png").unwrap();
    std::fs::write(
        root.join("src/view.rsx"),
        "[view]\ncol\n    svg src:\"badge.svg\"\n    image src:\"broken.png\"\n",
    )
    .unwrap();

    let report = bake_package(
        &root,
        &telar_project::ArtifactWriter::for_this_build("p", "1.0.0"),
    )
    .expect("the package has .rsx");
    let [problem] = report.problems.as_slice() else {
        panic!("one problem expected: {:?}", report.problems);
    };
    let ProblemKind::AssetUndecodable { asset, .. } = &problem.kind else {
        panic!("an undecodable asset expected: {problem:?}");
    };
    assert_eq!(asset.path, "broken.png");
    assert_eq!(problem.file, root.join("assets").join("broken.png"));
    let index = telar_project::read_index(&root.join(".telar"))
        .unwrap()
        .expect("the assets that decode are still baked");
    let paths: Vec<_> = index.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, vec!["badge.svg"]);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_stroke_asked_of_artwork_that_has_none_is_a_warning_on_its_line() {
    const BLURRED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><filter id="b"><feGaussianBlur stdDeviation="1"/></filter></defs><path d="M1 1 L9 9" stroke="#000" filter="url(#b)"/></svg>"##;
    const STROKED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M1 1 L9 9" stroke="currentColor"/></svg>"##;
    let root = temp_dir("bake_stroked");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/badge.svg"), ICON_SVG).unwrap();
    std::fs::write(root.join("assets/line.svg"), STROKED).unwrap();
    std::fs::write(root.join("assets/blurred.svg"), BLURRED).unwrap();
    let view = root.join("src/view.rsx");
    std::fs::write(
        &view,
        "[view]\ncol\n    svg src:\"line.svg\" stroke_width:1\n    svg src:\"blurred.svg\"\n    svg src:\"blurred.svg\" stroke_width:1\n    svg src:\"badge.svg\" stroke_width:1\n",
    )
    .unwrap();

    let report = bake_package(
        &root,
        &telar_project::ArtifactWriter::for_this_build("p", "1.0.0"),
    )
    .expect("the package has .rsx");
    assert_eq!(report.baked, 3);
    let [pixels, filled] = report.problems.as_slice() else {
        panic!("two problems expected: {:?}", report.problems);
    };
    for (problem, line, says) in [(pixels, 5, "as pixels"), (filled, 6, "is filled")] {
        assert_eq!(problem.severity(), Severity::Warning);
        assert_eq!(problem.file, view);
        assert!(
            matches!(problem.origin(), Some(crate::problem::Origin::Line(at)) if at == line),
            "{problem}"
        );
        assert!(problem.to_string().contains(says), "{problem}");
    }

    let _ = std::fs::remove_dir_all(&root);
}
