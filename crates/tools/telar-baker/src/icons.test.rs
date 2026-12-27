use std::path::PathBuf;

use telar_project::{AssetKind, IconLicensesSection};

use super::*;
use crate::problem::Severity;

const OWN_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="currentColor"/></svg>"#;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/iconify")
}

fn package(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("telar_baker_icons_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("icons/app")).unwrap();
    std::fs::write(root.join("icons/app/logo.svg"), OWN_SVG).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo-app\"\n").unwrap();
    root
}

fn resolve(package_dir: &Path, section: &IconsSection, refs: &[IdRef]) -> ResolvedIcons {
    resolve_with(package_dir, section, refs, Recording::default())
}

fn section() -> IconsSection {
    IconsSection {
        iconify: Some(fixtures().display().to_string()),
        svg: Some("icons".to_string()),
        ..IconsSection::default()
    }
}

fn literal(id: &str, line: usize) -> IdRef {
    IdRef {
        kind: AssetKind::Icon,
        tag: "icon".to_string(),
        prop: "name".to_string(),
        literal: Some(id.to_string()),
        written: format!("\"{id}\""),
        file: PathBuf::from("src/app.rsx"),
        line,
        stroke: None,
    }
}

fn baked_ids(resolved: &ResolvedIcons) -> Vec<String> {
    resolved
        .icons
        .iter()
        .map(|icon| icon.id.to_string())
        .collect()
}

#[test]
fn own_svgs_and_iconify_sets_resolve_and_are_recorded() {
    let root = package("record");
    let resolved = resolve(
        &root,
        &section(),
        &[
            literal("demo:home", 1),
            literal("app:logo", 2),
            literal("demo:home", 3),
        ],
    );
    assert!(resolved.problems.is_empty(), "{:?}", resolved.problems);
    assert_eq!(baked_ids(&resolved), vec!["app:logo", "demo:home"]);

    let record = read_icon_record(&root)
        .expect("the record reads")
        .expect("a record is written");
    assert!(record.sets["app"].own);
    assert_eq!(
        record.sets["demo"]
            .info
            .as_ref()
            .unwrap()
            .license
            .as_ref()
            .unwrap()
            .spdx
            .as_deref(),
        Some("MIT")
    );
    assert!(record.icons["demo:home"].origin.ends_with("demo.json"));

    let notice = std::fs::read_to_string(root.join(".telar").join(ICONS_NOTICE_FILENAME)).unwrap();
    assert!(notice.starts_with("Icons in demo-app"), "{notice}");
    assert!(
        notice.contains("demo — Demo Icons\n  License: MIT"),
        "{notice}"
    );
    assert!(
        notice.contains("app\n  demo-app's own artwork.\n  Icons: logo"),
        "{notice}"
    );
}

#[test]
fn an_own_svg_redraws_a_sets_icon_under_its_name() {
    let root = package("override");
    std::fs::create_dir_all(root.join("icons/demo")).unwrap();
    std::fs::write(root.join("icons/demo/home.svg"), OWN_SVG).unwrap();
    let resolved = resolve(&root, &section(), &[literal("demo:home", 1)]);
    assert_eq!(resolved.icons[0].svg, OWN_SVG.as_bytes());
}

#[test]
fn an_id_no_source_has_is_an_error_naming_the_sources() {
    let root = package("missing");
    let resolved = resolve(&root, &section(), &[literal("demo:nothing", 7)]);
    assert!(resolved.icons.is_empty());
    let [problem] = resolved.problems.as_slice() else {
        panic!("one problem expected: {:?}", resolved.problems);
    };
    let ProblemKind::IconNotFound { line, id, searched } = &problem.kind else {
        panic!("an id no source has expected: {problem:?}");
    };
    assert_eq!((*line, id.as_str()), (7, "demo:nothing"));
    assert_eq!(problem.file, Path::new("src/app.rsx"));
    assert!(searched.contains("the SVG folder"), "{searched}");
    assert!(searched.contains("the Iconify sets in"), "{searched}");
}

#[test]
fn a_bare_name_without_a_default_set_is_an_error() {
    let root = package("invalid");
    let resolved = resolve(&root, &section(), &[literal("home", 4)]);
    let [problem] = resolved.problems.as_slice() else {
        panic!("one problem expected: {:?}", resolved.problems);
    };
    let ProblemKind::IconIdInvalid { line: 4, error } = &problem.kind else {
        panic!("an invalid id on line 4 expected: {problem:?}");
    };
    assert_eq!(
        error,
        &icons_core::IconIdError::MissingSet {
            name: "home".to_string()
        }
    );
    let reason = problem.to_string();
    assert_eq!(problem.file, Path::new("src/app.rsx"));
    assert!(reason.contains("set:name"), "{reason}");
    assert!(reason.contains("[telar.icons] default_set"), "{reason}");
    assert!(resolved.icons.is_empty());
}

#[test]
fn a_bare_name_resolves_in_the_default_set_and_is_baked_under_its_full_id() {
    let root = package("default_set");
    let with_default = IconsSection {
        default_set: Some("demo".to_string()),
        ..section()
    };
    let resolved = resolve(
        &root,
        &with_default,
        &[
            literal("home", 1),
            literal("demo:home", 2),
            literal("app:logo", 3),
        ],
    );
    assert!(
        resolved
            .problems
            .iter()
            .all(|problem| problem.severity() == Severity::Warning),
        "{:?}",
        resolved.problems
    );
    assert_eq!(baked_ids(&resolved), vec!["app:logo", "demo:home"]);
    assert_eq!(
        read_icon_record(&root)
            .unwrap()
            .unwrap()
            .icons
            .keys()
            .collect::<Vec<_>>(),
        vec!["app:logo", "demo:home"]
    );
}

fn monochrome(resolved: &ResolvedIcons, id: &str) -> bool {
    resolved
        .icons
        .iter()
        .find(|icon| icon.id.to_string() == id)
        .unwrap_or_else(|| panic!("`{id}` was not baked"))
        .monochrome
}

#[test]
fn the_sets_palette_decides_whether_an_icon_is_tinted() {
    let root = package("palette");
    let resolved = resolve(
        &root,
        &section(),
        &[
            literal("brand:acme", 1),
            literal("mono:dot", 2),
            literal("demo:home", 3),
            literal("demo:badge", 4),
            literal("app:logo", 5),
        ],
    );
    assert!(
        resolved
            .problems
            .iter()
            .all(|problem| problem.severity() == Severity::Warning),
        "{:?}",
        resolved.problems
    );
    assert!(
        !monochrome(&resolved, "brand:acme"),
        "a one-color logo of a palette set keeps its color"
    );
    assert!(
        monochrome(&resolved, "mono:dot"),
        "a set declaring `palette: false` is tinted whatever its markup"
    );
    assert!(
        monochrome(&resolved, "demo:home"),
        "a set declaring no palette is tinted where it draws in currentColor"
    );
    assert!(
        !monochrome(&resolved, "demo:badge"),
        "a set declaring no palette keeps a fixed color"
    );
    assert!(
        monochrome(&resolved, "app:logo"),
        "an own SVG in currentColor is tinted"
    );
    let record = read_icon_record(&root).unwrap().unwrap();
    assert_eq!(
        record.sets["brand"].info.as_ref().unwrap().palette,
        Some(true)
    );
}

#[test]
fn an_attribution_set_warns_and_still_bakes() {
    let root = package("attrib_warn");
    let resolved = resolve(&root, &section(), &[literal("attrib:dot", 1)]);
    assert_eq!(baked_ids(&resolved), vec!["attrib:dot"]);
    let [problem] = resolved.problems.as_slice() else {
        panic!("one problem expected: {:?}", resolved.problems);
    };
    let ProblemKind::IconSetUnlisted { line, set, message } = &problem.kind else {
        panic!("an unlisted set expected: {problem:?}");
    };
    assert_eq!((*line, set.as_str()), (1, "attrib"));
    assert!(message.contains("CC-BY-4.0"), "{message}");
    assert_eq!(problem.file, Path::new("src/app.rsx"));
}

#[test]
fn a_refused_set_is_an_error_and_is_not_baked() {
    let root = package("attrib_fail");
    let strict = IconsSection {
        licenses: IconLicensesSection {
            allow: Vec::new(),
            unlisted: Some(UnlistedLicense::Fail),
        },
        ..section()
    };
    let resolved = resolve(
        &root,
        &strict,
        &[
            literal("demo:home", 1),
            literal("attrib:dot", 3),
            literal("attrib:dot", 4),
        ],
    );
    assert_eq!(baked_ids(&resolved), vec!["demo:home"]);
    let [problem] = resolved.problems.as_slice() else {
        panic!("one problem expected: {:?}", resolved.problems);
    };
    let ProblemKind::IconSetRefused { line, set, message } = &problem.kind else {
        panic!("a refused set expected: {problem:?}");
    };
    assert_eq!((*line, set.as_str()), (3, "attrib"));
    assert!(message.contains("unlisted = \"fail\""), "{message}");
    let record = read_icon_record(&root).unwrap().unwrap();
    assert!(!record.sets.contains_key("attrib"));
}

#[test]
fn the_allowlist_accepts_an_attribution_set() {
    let root = package("attrib_allowed");
    let allowed = IconsSection {
        licenses: IconLicensesSection {
            allow: vec!["CC-BY-4.0".to_string()],
            unlisted: Some(UnlistedLicense::Fail),
        },
        ..section()
    };
    let resolved = resolve(&root, &allowed, &[literal("attrib:dot", 1)]);
    assert!(resolved.problems.is_empty(), "{:?}", resolved.problems);
}

#[test]
fn a_provider_icon_already_fetched_is_reused_without_the_network() {
    let root = package("cached");
    let provider = "http://127.0.0.1:9";
    let id = IconId::parse("remote:bell").unwrap();
    std::fs::create_dir_all(root.join(".telar/icons/remote")).unwrap();
    std::fs::write(root.join(".telar/icons/remote/bell.svg"), OWN_SVG).unwrap();
    let record = IconRecord {
        format: RECORD_FORMAT,
        provider: Some(provider.to_string()),
        sets: [(
            "remote".to_string(),
            RecordedSet {
                own: false,
                info: Some(SetInfo {
                    license: Some(icons_core::License {
                        spdx: Some("MIT".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
            },
        )]
        .into(),
        icons: [(
            id.to_string(),
            RecordedIcon {
                origin: format!("{provider}/remote.json?icons=bell"),
                from_provider: true,
            },
        )]
        .into(),
        dependencies: BTreeMap::new(),
    };
    write_record(&root, &record, false).unwrap();
    let from_provider = IconsSection {
        provider: Some(provider.to_string()),
        ..IconsSection::default()
    };
    let resolved = resolve(&root, &from_provider, &[literal("remote:bell", 1)]);
    assert!(
        resolved
            .problems
            .iter()
            .all(|problem| problem.severity() == Severity::Warning),
        "{:?}",
        resolved.problems
    );
    assert_eq!(
        resolved.icons,
        vec![BakedIcon {
            id,
            svg: OWN_SVG.as_bytes().to_vec(),
            monochrome: true,
            file: PathBuf::from("src/app.rsx"),
            line: 1,
        }]
    );
}

#[test]
fn nothing_to_bake_clears_the_record_the_notice_and_the_cache() {
    let root = package("cleared");
    resolve(&root, &section(), &[literal("demo:home", 1)]);
    std::fs::create_dir_all(root.join(".telar/icons/remote")).unwrap();
    std::fs::write(root.join(".telar/icons/remote/bell.svg"), OWN_SVG).unwrap();
    resolve(&root, &section(), &[]);
    assert_eq!(read_icon_record(&root), Ok(None));
    assert!(!root.join(".telar").join(ICONS_NOTICE_FILENAME).exists());
    assert!(!root.join(".telar/icons").exists());
}

#[test]
fn a_record_that_cannot_be_read_or_is_in_another_format_is_an_error_not_an_absence() {
    let root = package("record_garbled");
    std::fs::create_dir_all(root.join(".telar")).unwrap();
    let record_path = root.join(".telar").join(ICONS_RECORD_FILENAME);

    std::fs::write(&record_path, "{ not json").unwrap();
    let error = read_icon_record(&root).expect_err("garbled JSON is not a missing record");
    assert!(error.contains(ICONS_RECORD_FILENAME), "{error}");

    let future = IconRecord {
        format: RECORD_FORMAT + 1,
        ..IconRecord::default()
    };
    std::fs::write(&record_path, serde_json::to_string(&future).unwrap()).unwrap();
    let error = read_icon_record(&root).expect_err("a format this bake does not read");
    assert!(
        error.contains(&format!("format {}", RECORD_FORMAT + 1)),
        "{error}"
    );
}

#[test]
fn a_bake_over_a_garbled_record_warns_and_replaces_it() {
    let root = package("record_replaced");
    std::fs::create_dir_all(root.join(".telar")).unwrap();
    std::fs::write(
        root.join(".telar").join(ICONS_RECORD_FILENAME),
        "{ not json",
    )
    .unwrap();

    let resolved = resolve(&root, &section(), &[literal("app:logo", 1)]);

    let [problem] = resolved.problems.as_slice() else {
        panic!("one problem expected: {:?}", resolved.problems);
    };
    let ProblemKind::IconRecordUnreadable { problem: unread } = &problem.kind else {
        panic!("an unreadable record expected: {problem:?}");
    };
    assert!(unread.contains(ICONS_RECORD_FILENAME), "{unread}");
    assert_eq!(problem.severity(), Severity::Warning);
    let record = read_icon_record(&root)
        .expect("the bake rewrote the record")
        .expect("a record is written");
    assert_eq!(record.icons.keys().collect::<Vec<_>>(), vec!["app:logo"]);
}
