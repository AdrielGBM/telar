use super::*;

#[test]
fn nsis_script_installs_and_uninstalls_the_renamed_exe() {
    let script = nsis_script(
        "demo",
        &super::super::tests::app_id(),
        "1.0",
        Path::new("C:\\repo\\target\\release\\demo.exe"),
        None,
        Path::new("C:\\repo\\target\\telar-dist\\demo_1.0_setup.exe"),
    );
    assert!(
        script.contains("OutFile \"C:\\repo\\target\\telar-dist\\demo_1.0_setup.exe\""),
        "{script}"
    );
    assert!(
        script.contains("File \"/oname=demo.exe\" \"C:\\repo\\target\\release\\demo.exe\""),
        "the installer must place the renamed exe:\n{script}"
    );
    assert!(
        script.contains("InstallDir \"$PROGRAMFILES64\\demo\""),
        "{script}"
    );
    assert!(
        script.contains("Delete \"$INSTDIR\\demo.exe\""),
        "the uninstaller must remove the same name it installed:\n{script}"
    );
    let listed = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\org.example.Demo";
    assert!(
        script.contains(&format!(
            "WriteRegStr HKLM \"{listed}\" \"DisplayVersion\" \"1.0\""
        )),
        "{script}"
    );
    let removes = script
        .find(r"DeleteRegKey HKLM ")
        .expect("an entry is removed");
    assert!(
        removes < script.find("WriteRegStr HKLM").unwrap(),
        "an entry another id left for the same folder goes before this one is written:\n{script}"
    );
    assert!(
        script.contains(&format!("DeleteRegKey HKLM \"{listed}\"")),
        "the uninstaller must take the application off the list it added it to:\n{script}"
    );
    assert!(
        !script.contains("ICONS-LICENSES.txt"),
        "a package that baked no icon installs no notice:\n{script}"
    );
}

#[test]
fn the_icon_notice_is_installed_beside_the_exe_and_uninstalled() {
    let staging = super::super::tests::Staging::new("nsis", true);
    let script_path = stage_nsis(
        &staging.out,
        &staging.bin_path,
        &staging.package_dir,
        "demo",
        &super::super::tests::app_id(),
        "1.0",
        Path::new("C:\\out\\demo_setup.exe"),
    );
    let script = std::fs::read_to_string(&script_path).unwrap();
    let staged = staging.out.join("ICONS-LICENSES.txt");
    assert_eq!(
        staging.notice_at("ICONS-LICENSES.txt").as_deref(),
        Some(super::super::tests::NOTICE)
    );
    assert!(
        script.contains(&format!(
            "    File \"/oname=ICONS-LICENSES.txt\" \"{}\"\n",
            staged.display()
        )),
        "{script}"
    );
    assert!(
        script.contains("    Delete \"$INSTDIR\\ICONS-LICENSES.txt\"\n"),
        "{script}"
    );
    let installed = script.find("ICONS-LICENSES.txt").unwrap();
    assert!(
        installed > script.find("SetOutPath $INSTDIR").unwrap(),
        "the notice is installed into the install directory:\n{script}"
    );
}

#[test]
fn two_packages_of_one_workspace_stage_in_different_directories() {
    let root = Path::new("/workspace");
    let catalogue = nsis_staging_dir(&package_dist_dir(root, "catalogue"));
    let sandbox = nsis_staging_dir(&package_dist_dir(root, "sandbox"));
    assert_ne!(catalogue, sandbox);
    assert!(catalogue.starts_with(super::super::dist_dir(root).join("catalogue")));
    assert!(sandbox.starts_with(super::super::dist_dir(root).join("sandbox")));
}
