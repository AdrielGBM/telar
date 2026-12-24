use super::*;

#[test]
fn info_plist_carries_bundle_identity_and_version() {
    let plist = info_plist("demo", &super::super::tests::app_id(), "1.2.3");
    assert!(
        plist.contains("<key>CFBundleExecutable</key><string>demo</string>"),
        "{plist}"
    );
    assert!(
        plist.contains("<key>CFBundleIdentifier</key><string>org.example.Demo</string>"),
        "{plist}"
    );
    assert!(
        plist.contains("<key>CFBundleShortVersionString</key><string>1.2.3</string>"),
        "{plist}"
    );
}

#[test]
fn an_id_macos_takes_no_bundle_under_is_refused() {
    let named = |id: &str| TelarSection {
        app_id: Some(AppId::parse(id).unwrap()),
        ..TelarSection::default()
    };
    let error = check_bundle_id("demo", &named("org.example.my_demo")).unwrap_err();
    assert!(error.contains("`org.example.my_demo`"), "{error}");
    assert!(error.contains("telar.toml"), "{error}");
    assert_eq!(
        check_bundle_id("demo", &named("org.example.my-demo")),
        Ok(())
    );
    assert_eq!(check_bundle_id("my_demo", &TelarSection::default()), Ok(()));
}

#[test]
fn the_icon_notice_lands_in_the_bundles_resources() {
    let staging = super::super::tests::Staging::new("dmg", true);
    stage_app_bundle(
        &staging.out,
        &staging.bin_path,
        &staging.package_dir,
        "demo",
        &super::super::tests::app_id(),
        "1.0.0",
    );
    assert!(staging.out.join("demo.app/Contents/MacOS/demo").is_file());
    assert_eq!(
        staging
            .notice_at("demo.app/Contents/Resources/ICONS-LICENSES.txt")
            .as_deref(),
        Some(super::super::tests::NOTICE)
    );
}

#[test]
fn two_packages_of_one_workspace_stage_in_different_directories() {
    let root = Path::new("/workspace");
    let catalogue = dmg_staging_dir(&package_dist_dir(root, "catalogue"));
    let sandbox = dmg_staging_dir(&package_dist_dir(root, "sandbox"));
    assert_ne!(catalogue, sandbox);
    assert!(catalogue.starts_with(super::super::dist_dir(root).join("catalogue")));
    assert!(sandbox.starts_with(super::super::dist_dir(root).join("sandbox")));
}
