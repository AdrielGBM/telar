//! Packaging a Linux AppImage.

use std::path::{Path, PathBuf};
use std::process::Command;

use telar_project::AppId;

use super::super::config::TelarSection;
use super::{
    ReleaseBuild, create_dir_or_exit, desktop_entry_file, desktop_entry_name, doc_dir,
    package_dist_dir, run_bundler_tool, run_release_build, set_executable, stage_binary,
    stage_icon_notice, write_or_exit,
};

// Minimal valid 1x1 transparent PNG; appimagetool requires an icon, and rsx apps carry their own assets so a real icon is unnecessary.
const MINIMAL_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0xf8, 0xcf, 0x50,
    0x0f, 0x00, 0x03, 0x86, 0x01, 0x80, 0x5a, 0x34, 0x7d, 0x6b, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn apprun_script(name: &str) -> String {
    format!(
        "#!/bin/sh\nHERE=\"$(dirname \"$(readlink -f \"$0\")\")\"\nexec \"$HERE/usr/bin/{name}\" \"$@\"\n"
    )
}

/// The AppDir `appimagetool` packs, laid out like the root it stands in for: the binary under `usr/bin`, the icon license notice under `usr/share/doc/<name>`.
fn stage_appdir(
    appdir: &Path,
    bin_path: &Path,
    package_dir: &Path,
    package_name: &str,
    app_id: &AppId,
) {
    // Clear any previous AppDir so stale files never leak into the image.
    let _ = std::fs::remove_dir_all(appdir);
    let bin_dir = appdir.join("usr").join("bin");
    create_dir_or_exit(&bin_dir);

    let apprun = appdir.join("AppRun");
    write_or_exit(&apprun, apprun_script(package_name));
    set_executable(&apprun);
    write_or_exit(
        &appdir.join(desktop_entry_name(app_id)),
        desktop_entry_file(package_name, app_id, true),
    );
    write_or_exit(&appdir.join(format!("{package_name}.png")), MINIMAL_PNG);
    stage_binary(bin_path, &bin_dir.join(package_name));
    stage_icon_notice(package_dir, &doc_dir(appdir, package_name));
}

/// The AppDir `appimagetool` packs, inside the package's own directory.
fn appdir_path(package_dist_dir: &Path, package_name: &str) -> PathBuf {
    package_dist_dir.join(format!("{package_name}.AppDir"))
}

pub(crate) fn build_appimage(cargo_args: Vec<String>, config: TelarSection) -> ! {
    let ReleaseBuild {
        bin_path,
        resolved,
        app_id,
    } = run_release_build(cargo_args, config);
    let package_name = resolved.name.clone();
    // appimagetool wants the host arch label (x86_64/aarch64), which is exactly what Rust reports.
    let arch = std::env::consts::ARCH;

    let dist_dir = package_dist_dir(&resolved.workspace_root, &package_name);
    let appdir = appdir_path(&dist_dir, &package_name);
    stage_appdir(
        &appdir,
        &bin_path,
        &resolved.package_dir,
        &package_name,
        &app_id,
    );

    let appimage_path = dist_dir.join(format!("{package_name}-{arch}.AppImage"));
    // The AppImage bundles only the binary and its notices (rsx embeds its assets) and relies on the host's wayland/vulkan libraries at runtime.
    let mut cmd = Command::new("appimagetool");
    cmd.arg(&appdir).arg(&appimage_path).env("ARCH", arch);
    run_bundler_tool(
        &mut cmd,
        "AppImage",
        &appimage_path,
        Some(
            "[cargo-telar] `appimagetool` is required for --format appimage but was not found on PATH. Get it from https://github.com/AppImage/appimagetool/releases (on NixOS run it via `nix shell nixpkgs#appimage-run`).",
        ),
    )
}

#[cfg(test)]
#[path = "appimage.test.rs"]
mod tests;
