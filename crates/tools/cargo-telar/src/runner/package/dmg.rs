//! Packaging a macOS `.dmg`.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::super::config::{TelarSection, default_app_id};
use super::{
    create_dir_or_exit, package_dist_dir, run_bundler_tool, run_release_build, stage_binary,
    stage_icon_notice, write_or_exit,
};

fn info_plist(name: &str, version: &str) -> String {
    let bundle_id = default_app_id(name);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>{name}</string>
    <key>CFBundleDisplayName</key><string>{name}</string>
    <key>CFBundleIdentifier</key><string>{bundle_id}</string>
    <key>CFBundleExecutable</key><string>{name}</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleVersion</key><string>{version}</string>
    <key>CFBundleShortVersionString</key><string>{version}</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#
    )
}

/// The `<name>.app` bundle `hdiutil` puts in the image: `Info.plist`, the binary under `Contents/MacOS`, and the icon license notice under `Contents/Resources`, where a bundle keeps every file that is not code.
fn stage_app_bundle(
    staging: &Path,
    bin_path: &Path,
    package_dir: &Path,
    package_name: &str,
    version: &str,
) {
    let _ = std::fs::remove_dir_all(staging);
    let contents = staging.join(format!("{package_name}.app")).join("Contents");
    let macos_dir = contents.join("MacOS");
    create_dir_or_exit(&macos_dir);
    write_or_exit(
        &contents.join("Info.plist"),
        info_plist(package_name, version),
    );
    stage_binary(bin_path, &macos_dir.join(package_name));
    stage_icon_notice(package_dir, &contents.join("Resources"));
}

/// Where the `.app` bundle is staged for `hdiutil`, inside the package's own directory.
fn dmg_staging_dir(package_dist_dir: &Path) -> PathBuf {
    package_dist_dir.join("dmg-staging")
}

pub(crate) fn build_dmg(cargo_args: Vec<String>, config: TelarSection) -> ! {
    // hdiutil only exists on macOS and rsx does not cross-compile, so the bundle must be produced on a mac host.
    if !cfg!(target_os = "macos") {
        eprintln!(
            "[cargo-telar] `--format dmg` must run on macOS (it packages the host-built binary with hdiutil)."
        );
        std::process::exit(2);
    }
    let (bin_path, resolved) = run_release_build(cargo_args, config);
    let package_name = resolved.name.clone();
    let version = resolved.version.clone();

    let dist_dir = package_dist_dir(&resolved.workspace_root, &package_name);
    let staging = dmg_staging_dir(&dist_dir);
    stage_app_bundle(
        &staging,
        &bin_path,
        &resolved.package_dir,
        &package_name,
        &version,
    );

    let dmg_path = dist_dir.join(format!("{package_name}_{version}.dmg"));
    let mut cmd = Command::new("hdiutil");
    cmd.arg("create")
        .arg("-volname")
        .arg(&package_name)
        .arg("-srcfolder")
        .arg(&staging)
        .arg("-ov")
        .arg("-format")
        .arg("UDZO")
        .arg(&dmg_path);
    // No install hint: hdiutil ships with every macOS host and this format already refuses to run off-mac.
    run_bundler_tool(&mut cmd, "dmg", &dmg_path, None)
}

#[cfg(test)]
#[path = "dmg.test.rs"]
mod tests;
