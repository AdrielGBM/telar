use super::*;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf()
}

#[test]
fn a_project_reaches_every_package_of_the_checkout_from_where_it_will_be() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("not/yet/there");
    let source = TelarSource::new(Some(&repository()), &project).unwrap();

    std::fs::create_dir_all(&project).unwrap();
    for package in TelarPackage::ALL {
        let entry: toml::Table = toml::from_str(&source.requirement(package)).unwrap();
        assert!(!entry.contains_key("version"), "{entry}");
        let path = entry["path"].as_str().unwrap();
        assert!(!path.contains('\\'), "{path}");
        let manifest = CargoManifest::read(&project.join(path)).expect("a package is there");
        assert_eq!(manifest.package_name(), Some(package.name()));
    }
    assert_eq!(source.version(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_library_keeps_the_version_it_publishes_with_beside_the_path() {
    let root = tempfile::tempdir().unwrap();
    let source = TelarSource::new(Some(&repository()), root.path()).unwrap();
    let pinned = source.pinned(TelarPackage::Telar);
    let manifest: toml::Table = toml::from_str(&format!("telar = {{ {pinned} }}")).unwrap();
    let entry = manifest["telar"].as_table().unwrap();
    assert_eq!(
        entry["version"].as_str(),
        Some(concat!("=", env!("CARGO_PKG_VERSION")))
    );
    assert!(entry.contains_key("path"));
}

#[test]
fn a_directory_that_is_no_checkout_is_refused_saying_what_it_lacks() {
    let root = tempfile::tempdir().unwrap();
    let refused = |path: &Path| TelarSource::new(Some(path), root.path()).unwrap_err();

    let missing = refused(&root.path().join("nowhere"));
    assert!(missing.contains("nowhere"), "{missing}");

    let empty = refused(root.path());
    assert!(empty.contains("`[workspace]`"), "{empty}");

    std::fs::write(
        root.path().join("Cargo.toml"),
        "[workspace]\nmembers = []\n",
    )
    .unwrap();
    let another = refused(root.path());
    assert!(another.contains("called `telar`"), "{another}");
}
