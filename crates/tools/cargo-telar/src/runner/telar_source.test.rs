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

/// A project scaffolded for a `telar` this binary cannot write for would not compile, and is refused before a file of it exists.
#[test]
fn a_checkout_whose_telar_reads_other_formats_is_refused_naming_its_cli() {
    let root = tempfile::tempdir().unwrap();
    let write = |file: &str, contents: &str| {
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    };
    write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\", \"crates/tools/*\"]\n",
    );
    for package in TelarPackage::ALL {
        let name = package.name();
        write(
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"9.9.9\"\n"),
        );
    }
    write(
        "crates/tools/cargo-telar/Cargo.toml",
        "[package]\nname = \"cargo-telar\"\nversion = \"9.9.9\"\n",
    );

    let refused = TelarSource::new(Some(root.path()), &root.path().join("app")).unwrap_err();

    assert!(refused.contains("telar 9.9.9"), "{refused}");
    assert!(refused.contains("Nothing was written"), "{refused}");
    assert!(refused.contains("cargo install --path"), "{refused}");
}

/// Two drives share no root, so the path cannot be relative.
#[cfg(windows)]
#[test]
fn a_checkout_on_another_drive_is_named_as_people_write_it() {
    let project = Path::new(r"\\?\C:\apps\mine");
    assert_eq!(
        relative(Path::new(r"\\?\D:\telar\crates\telar"), project),
        "D:/telar/crates/telar"
    );
    assert_eq!(
        relative(Path::new(r"\\?\UNC\server\share\telar"), project),
        "//server/share/telar"
    );
}
