use super::*;

fn package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("telar_former_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().expect("a file is in a directory")).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn declared(name: &str, entries: &str) -> Result<BTreeMap<String, FormerTag>, String> {
    let dir = package(
        name,
        &[("telar.toml", &format!("[telar.former_tags]\n{entries}\n"))],
    );
    TelarManifest::load(&dir)
        .map(|manifest| manifest.telar.former_tags)
        .map_err(|error| error.to_string())
}

/// A view still writing a tag its crate no longer has is told the call written in its place, whether the crate is one of the prelude or the tag's own path names it.
#[test]
fn a_crate_says_what_took_the_place_of_its_former_tags() {
    let dir = package(
        "prelude",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\nui-kit = { path = \"kit\" }\n[workspace]\n",
            ),
            ("src/lib.rs", ""),
            (
                "kit/Cargo.toml",
                "[package]\nname = \"ui-kit\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
            ),
            ("kit/src/lib.rs", ""),
            (
                "kit/telar.toml",
                "[telar]\nlibrary = true\n[telar.former_tags]\nsection = \"card variant:ghost\"\nhandle = false\n",
            ),
        ],
    );
    let crates = ResolvedCrates::of(&dir);
    let prelude = [PreludeEntry::parse("ui_kit").unwrap()];
    let told = |tag: &str, prelude: &[PreludeEntry]| {
        crates
            .former_tag(tag, prelude)
            .map(|former| former.told(tag))
    };
    assert_eq!(
        told("section", &prelude).as_deref(),
        Some(
            "`section` is written `card variant:ghost` now: `cargo telar docs card` prints what it takes"
        )
    );
    assert_eq!(
        told("handle", &prelude).as_deref(),
        Some("`handle` is gone, and nothing took its place")
    );
    assert!(told("ui_kit::section", &[]).is_some());
    assert_eq!(
        told("section", &[]),
        None,
        "a crate not in scope has no say"
    );
    assert_eq!(told("sectoin", &prelude), None);
}

#[test]
fn a_former_tag_that_names_nothing_to_write_is_refused() {
    assert!(declared("written", "toggle = \"switch\"").is_ok());
    for (at, (entry, said)) in [
        ("toggle = \"\"", "the call written in its place"),
        ("toggle = true", "the call written in its place"),
        ("\"Toggle row\" = \"switch\"", "which is no tag"),
        ("toggle = \"toggle tone:ink\"", "written as itself"),
    ]
    .into_iter()
    .enumerate()
    {
        let error = declared(&at.to_string(), entry).expect_err(entry);
        assert!(error.contains(said), "{entry}: {error}");
    }
}
