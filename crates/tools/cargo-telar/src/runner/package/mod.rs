//! The bundlers, and the release build they all share.

use std::path::{Path, PathBuf};
use std::process::Command;

use telar_project::AppId;
use telar_protocol::RENDERER_BACKEND_VAR;

use super::artifacts::{build_binary, with_json_messages};
use super::config::{ResolvedPackage, TelarSection, resolve_package, split_android_flag};

mod appimage;
mod deb;
mod dmg;
mod nsis;
mod web;

pub(crate) use appimage::build_appimage;
pub(crate) use deb::build_deb;
pub(crate) use dmg::build_dmg;
pub(crate) use nsis::build_nsis;
pub(crate) use web::{
    SitePlan, WASM_TARGET, WebBuild, build_web, build_web_bundle, build_web_site, check_site_dir,
    compressible, media_type,
};

// Under the resolved target dir, next to the binary they package, so they inherit its gitignore and are never confused with the generated `.rsx/` source.
pub(crate) fn dist_dir(workspace_root: &Path) -> PathBuf {
    telar_project::find_target_dir(workspace_root).join("telar-dist")
}

/// Everything one package's builds write, staging and finished artifacts alike, so two packages built in one workspace never share a path.
pub(crate) fn package_dist_dir(workspace_root: &Path, package_name: &str) -> PathBuf {
    dist_dir(workspace_root).join(package_name)
}

// Reports success, forwards the tool's exit code, or exits 1 with an install hint when the binary is missing. Diverges, since every bundler ends here.
fn run_bundler_tool(
    cmd: &mut Command,
    success_label: &str,
    packaged_at: &Path,
    missing_hint: Option<&str>,
) -> ! {
    match cmd.status() {
        Ok(status) if status.success() => {
            eprintln!(
                "[cargo-telar] Packaged {success_label} at {}",
                packaged_at.display()
            );
            std::process::exit(0);
        }
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound
                && let Some(hint) = missing_hint
            {
                eprintln!("{hint}");
            } else {
                eprintln!(
                    "[cargo-telar] Failed to invoke {}: {e}",
                    cmd.get_program().to_string_lossy()
                );
            }
            std::process::exit(1);
        }
    }
}

/// What a bundler packages: the binary, the manifest fields it reads, and the id the installed application goes by, the one `telar::app!` and `telar::identity!` compile into it.
struct ReleaseBuild {
    bin_path: PathBuf,
    resolved: ResolvedPackage,
    app_id: AppId,
}

/// What a build that packages says of a `package` whose `telar.toml` names no `app_id`, so nobody ships under a made-up id unaware.
pub(crate) fn unnamed_app_note(config: &TelarSection, package: &str) -> Option<String> {
    if config.app_id.is_some() {
        return None;
    }
    let id = config.known_as(package);
    Some(format!(
        "[cargo-telar] `{package}` names no `app_id`, so it is packaged as `{id}`. Before anyone installs it, give it an id of your own under `[telar]` in its telar.toml, such as `app_id = \"org.example.Notes\"`: a new id later is another application to the system."
    ))
}

fn run_release_build(cargo_args: Vec<String>, config: TelarSection) -> ReleaseBuild {
    let (_android, rest) = split_android_flag(cargo_args);

    let build_args = release_build_args(&rest);
    eprintln!("[cargo-telar] Building release binary...");
    let resolved = resolve_package(&rest).unwrap_or_else(|error| error.exit());
    let built = build_binary(
        Command::new("cargo").args(&build_args).env(
            RENDERER_BACKEND_VAR,
            config.backend.unwrap_or_default().as_str(),
        ),
        &resolved,
    );
    match built {
        Ok(bin_path) => {
            if let Some(note) = unnamed_app_note(&config, &resolved.name) {
                eprintln!("{note}");
            }
            ReleaseBuild {
                bin_path,
                app_id: config.known_as(&resolved.name),
                resolved,
            }
        }
        Err(e) => {
            eprintln!("[cargo-telar] {e}");
            std::process::exit(1);
        }
    }
}

fn release_build_args(cargo_args: &[String]) -> Vec<String> {
    let mut args = vec!["build".to_string()];
    args.extend(cargo_args.iter().cloned());
    with_json_messages(&mut args);
    args
}

pub(crate) fn build_desktop_dir(cargo_args: Vec<String>, config: TelarSection) -> ! {
    let ReleaseBuild {
        bin_path, resolved, ..
    } = run_release_build(cargo_args, config);
    let package_name = resolved.name.clone();

    let dist_dir = package_dist_dir(&resolved.workspace_root, &package_name);
    stage_desktop_dir(&dist_dir, &bin_path, &resolved.package_dir, &package_name);

    eprintln!(
        "[cargo-telar] Packaged desktop build at {}",
        dist_dir.display()
    );
    std::process::exit(0);
}

/// The executable, named for the package with the extension its system runs it by, and the icon license notice beside it. Assets are embedded in the binary, so nothing else ships.
fn stage_desktop_dir(dist_dir: &Path, bin_path: &Path, package_dir: &Path, package_name: &str) {
    create_dir_or_exit(dist_dir);
    let executable = match bin_path.extension() {
        Some(extension) => Path::new(package_name).with_added_extension(extension),
        None => PathBuf::from(package_name),
    };
    stage_binary(bin_path, &dist_dir.join(executable));
    stage_icon_notice(package_dir, dist_dir);
}

/// The license notice of the icons baked into the package at `package_dir` and into the crates it is built with, when they baked any.
pub(crate) fn icon_notice(package_dir: &Path) -> Option<PathBuf> {
    let notice = package_dir
        .join(".telar")
        .join(telar_baker::ICONS_NOTICE_FILENAME);
    notice.is_file().then_some(notice)
}

/// Copies the [`icon_notice`] into `dir`, where the format keeps third-party notices, answering where it landed. Nothing ships when the bake wrote none.
fn stage_icon_notice(package_dir: &Path, dir: &Path) -> Option<PathBuf> {
    copy_icon_notice(package_dir, &dir.join(telar_baker::ICONS_NOTICE_FILENAME))
}

/// Copies the [`icon_notice`] to `to`, answering `to`, or `None` when the bake wrote none.
pub(crate) fn copy_icon_notice(package_dir: &Path, to: &Path) -> Option<PathBuf> {
    let notice = icon_notice(package_dir)?;
    if let Some(dir) = to.parent() {
        create_dir_or_exit(dir);
    }
    if let Err(e) = std::fs::copy(&notice, to) {
        eprintln!(
            "[cargo-telar] Failed to copy {} to {}: {e}",
            notice.display(),
            to.display()
        );
        std::process::exit(1);
    }
    Some(to.to_path_buf())
}

/// Where the icon license notice of an APK lands: beside it, since cargo-apk packs only the `assets` directory the package's own manifest names and nothing can be added to a signed APK without signing it again.
pub(crate) fn apk_notice_path(dist_dir: &Path, package_name: &str) -> PathBuf {
    dist_dir.join(format!(
        "{package_name}-{}",
        telar_baker::ICONS_NOTICE_FILENAME
    ))
}

/// Where a Linux package keeps a package's documentation, licenses among it: `/usr/share/doc/<name>/` under the root it installs from.
fn doc_dir(root: &Path, package_name: &str) -> PathBuf {
    root.join("usr")
        .join("share")
        .join("doc")
        .join(package_name)
}

/// The file name of the desktop entry of the application `app_id`: what a Wayland compositor finds the entry of a window by.
fn desktop_entry_name(app_id: &AppId) -> String {
    format!("{app_id}.desktop")
}

/// The desktop entry of `name`, whose windows are of the class `app_id`: what an X11 desktop finds the entry of a window by.
fn desktop_entry_file(name: &str, app_id: &AppId, icon: bool) -> String {
    let mut entry = format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={name}\nStartupWMClass={app_id}\nCategories=Utility;\n"
    );
    if icon {
        entry.push_str(&format!("Icon={name}\n"));
    }
    entry
}

#[cfg(unix)]
fn set_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)) {
        eprintln!(
            "[cargo-telar] Warning: failed to set 0755 on {}: {e}",
            path.display()
        );
    }
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) {}

fn write_or_exit(path: &Path, contents: impl AsRef<[u8]>) {
    if let Err(e) = std::fs::write(path, contents) {
        eprintln!("[cargo-telar] Failed to write {}: {e}", path.display());
        std::process::exit(1);
    }
}

fn create_dir_or_exit(path: &Path) {
    if let Err(e) = std::fs::create_dir_all(path) {
        eprintln!("[cargo-telar] Failed to create {}: {e}", path.display());
        std::process::exit(1);
    }
}

fn stage_binary(bin_path: &Path, dest: &Path) {
    if let Err(e) = std::fs::copy(bin_path, dest) {
        eprintln!("[cargo-telar] Failed to copy binary into staging: {e}");
        std::process::exit(1);
    }
    set_executable(dest);
}

#[cfg(test)]
#[path = "package.test.rs"]
mod tests;

/// The message for a tool the build needs and cannot find.
pub(crate) fn tool_missing(tool: &str, install: &str) -> String {
    format!("`{tool}` is not installed, and the web build needs it.\n  Install it with: {install}")
}
