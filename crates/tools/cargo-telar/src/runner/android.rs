//! Building, installing and launching on an Android device.

use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use telar_project::AppId;
use telar_project::protocol::RENDERER_BACKEND_VAR;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::artifacts::{build_with_diagnostics, with_json_messages};
use super::config::{
    AndroidMetadata, AndroidSigning, ResolvedPackage, TelarSection, resolve_package,
    split_android_flag,
};
use super::package::{apk_notice_path, copy_icon_notice, package_dist_dir, unnamed_app_note};

/// The activity every APK cargo-telar builds runs the app in: a `NativeActivity` that also hears what the activities it starts answer.
pub(crate) const TELAR_ACTIVITY: &str = "dev.telar.TelarActivity";

/// The compiled [`TELAR_ACTIVITY`], rebuilt from `android/java` by `android/build-dex.sh`.
const TELAR_ACTIVITY_DEX: &[u8] = include_bytes!("../../android/classes.dex");

const DEX_ENTRY: &str = "classes.dex";

const ZIPALIGN: &str = if cfg!(windows) {
    "zipalign.exe"
} else {
    "zipalign"
};

const APKSIGNER: &str = if cfg!(windows) {
    "apksigner.bat"
} else {
    "apksigner"
};

/// The password of the debug keystore cargo-apk creates, and of a dev keystore named without one.
const DEFAULT_KEYSTORE_PASSWORD: &str = "android";

// The password reaches apksigner through its environment rather than its arguments, which any process on the machine can read.
const KEYSTORE_PASSWORD_VAR: &str = "CARGO_TELAR_KEYSTORE_PASSWORD";

pub(crate) fn resolve_ndk_root() -> Option<String> {
    if let Ok(v) = std::env::var("ANDROID_NDK_ROOT")
        && !v.is_empty()
    {
        return Some(v);
    }
    let android_home = std::env::var("ANDROID_HOME").ok()?;
    let ndk_dir = Path::new(&android_home).join("ndk");
    let mut versions: Vec<_> = std::fs::read_dir(&ndk_dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .collect();
    versions.sort_by_key(|e| e.file_name());
    Some(versions.last()?.path().to_string_lossy().into_owned())
}

fn android_metadata(resolved: &ResolvedPackage) -> Option<&AndroidMetadata> {
    resolved.package.metadata.as_ref()?.android.as_ref()
}

/// The oldest Android an app runs on, as its API level: the first with `libnativewindow`, which the software renderer links. cargo-apk's own default is older.
const OLDEST_ANDROID: u32 = 26;

/// The Android an app is written for, as its API level: the behavior a newer one gives it.
const TARGET_ANDROID: u32 = 36;

/// The `[package.metadata.android.sdk]` table that says which Android versions the APK installs on and which it is written for.
pub(crate) fn android_sdk_metadata() -> String {
    format!(
        "[package.metadata.android.sdk]\nmin_sdk_version = {OLDEST_ANDROID}\ntarget_sdk_version = {TARGET_ANDROID}\n"
    )
}

/// Whether `android`, a package's `[package.metadata.android]`, leaves out every Android an app does not run on; the error says what to write.
pub(super) fn check_oldest_android(
    package: &str,
    android: Option<&AndroidMetadata>,
) -> Result<(), String> {
    let declared = android.and_then(|android| android.sdk.min_sdk_version);
    let said = match declared {
        Some(level) if level >= OLDEST_ANDROID => return Ok(()),
        Some(level) => format!("says {level}"),
        None => "says none, and cargo-apk's own is older".to_string(),
    };
    Err(format!(
        "`{package}` needs a `min_sdk_version` of {OLDEST_ANDROID} or more, the oldest Android an app runs on, and its Cargo.toml {said}. It needs:\n\n{}",
        android_sdk_metadata()
    ))
}

/// The `[package.metadata.android]` table that makes cargo-apk build the APK as the application `app_id`.
pub(crate) fn package_id_metadata(app_id: &AppId) -> String {
    format!("[package.metadata.android]\npackage = \"{app_id}\"\n")
}

/// Whether `android`, a package's `[package.metadata.android]`, names the id `config` gives the application, since cargo-apk reads no other; the error says which key to change.
pub(super) fn check_package_id(
    package: &str,
    android: Option<&AndroidMetadata>,
    config: &TelarSection,
) -> Result<(), String> {
    let app_id = config.known_as(package);
    if app_id.as_str().contains('-') {
        return Err(format!(
            "Android takes no `-` in an application's id, and `{package}` is `{app_id}`. Change `app_id` under `[telar]` in its telar.toml."
        ));
    }
    match android.and_then(|android| android.package.as_deref()) {
        Some(declared) if declared == app_id.as_str() => Ok(()),
        Some(declared) if config.app_id.is_none() => Err(format!(
            "the Cargo.toml of `{package}` names its APK `{declared}`, and its telar.toml names no id. Add to its telar.toml, under `[telar]`:\n\napp_id = \"{declared}\"\n"
        )),
        _ => Err(format!(
            "`{package}` is the application `{app_id}`, and its APK has to be named so too. Its Cargo.toml needs:\n\n{}",
            package_id_metadata(&app_id)
        )),
    }
}

/// The `[package.metadata.android]` tables that make cargo-apk declare [`TELAR_ACTIVITY`] as the app's activity, load its code and hand the links opened while the app runs to the activity already there.
pub(crate) fn telar_activity_metadata() -> String {
    format!(
        "[package.metadata.android.application]\nhas_code = true\n\n[package.metadata.android.application.activity]\nname = \"{TELAR_ACTIVITY}\"\nlaunch_mode = \"singleTop\"\n"
    )
}

/// Whether `android`, a package's `[package.metadata.android]`, declares [`TELAR_ACTIVITY`] with its code loaded, in a launch mode that opens a link in the activity already running; the error names every key, as the tables to add.
pub(super) fn check_telar_activity(
    package: &str,
    android: Option<&AndroidMetadata>,
) -> Result<(), String> {
    let declared = android.is_some_and(|android| {
        let activity = &android.application.activity;
        let launch_mode = activity.launch_mode.as_deref().unwrap_or("standard");
        android.application.has_code
            && activity.name.as_deref() == Some(TELAR_ACTIVITY)
            && launch_mode != "standard"
    });
    match declared {
        true => Ok(()),
        false => Err(format!(
            "`{package}` must run in {TELAR_ACTIVITY}, the activity cargo telar adds to its APK. Add to its Cargo.toml:\n\n{}",
            telar_activity_metadata()
        )),
    }
}

/// The cargo profile an APK is built with: it names the directory cargo-apk writes the APK under, and the keystore cargo-apk signs it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApkProfile {
    Dev,
    Release,
}

impl ApkProfile {
    // cargo-apk takes no `--message-format`, so it reports no artifact to read the APK's path from; it is rebuilt from the profile flag every caller here passes.
    fn of(args: &[String]) -> Self {
        match args.iter().any(|arg| arg == "--release") {
            true => Self::Release,
            false => Self::Dev,
        }
    }

    fn target_subdir(self) -> &'static str {
        match self {
            Self::Dev => "debug",
            Self::Release => "release",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Release => "release",
        }
    }
}

fn apk_path(resolved: &ResolvedPackage, args: &[String]) -> PathBuf {
    telar_project::find_target_dir(&resolved.workspace_root)
        .join(ApkProfile::of(args).target_subdir())
        .join("apk")
        .join(format!("{}.apk", resolved.name))
}

#[derive(Debug, PartialEq)]
struct Keystore {
    path: PathBuf,
    password: String,
}

/// The keystore cargo-apk signed a `profile` APK with, chosen as it chooses: `CARGO_APK_<PROFILE>_KEYSTORE` and its `_PASSWORD` from `env`, then `[package.metadata.android.signing.<profile>]`, then, for a dev build, `debug_keystore`.
fn apk_keystore(
    profile: ApkProfile,
    env: &dyn Fn(&str) -> Option<String>,
    signing: &BTreeMap<String, AndroidSigning>,
    package_dir: &Path,
    debug_keystore: Option<PathBuf>,
) -> Result<Keystore, String> {
    let keystore_var = format!("CARGO_APK_{}_KEYSTORE", profile.name().to_uppercase());
    let password_var = format!("{keystore_var}_PASSWORD");
    match (env(&keystore_var), env(&password_var), profile) {
        (Some(path), Some(password), _) => Ok(Keystore {
            path: PathBuf::from(path),
            password,
        }),
        (Some(path), None, ApkProfile::Dev) => Ok(Keystore {
            path: PathBuf::from(path),
            password: DEFAULT_KEYSTORE_PASSWORD.to_string(),
        }),
        (Some(_), None, ApkProfile::Release) => Err(format!(
            "`{keystore_var}` is set without `{password_var}`; a release keystore needs both"
        )),
        (None, _, _) => match (signing.get(profile.name()), profile) {
            (Some(signing), _) => Ok(Keystore {
                path: package_dir.join(&signing.path),
                password: signing.keystore_password.clone(),
            }),
            (None, ApkProfile::Dev) => debug_keystore
                .map(|path| Keystore {
                    path,
                    password: DEFAULT_KEYSTORE_PASSWORD.to_string(),
                })
                .ok_or_else(|| "no home directory to find the debug keystore in".to_string()),
            (None, ApkProfile::Release) => Err(format!(
                "no release keystore: set `{keystore_var}` and `{password_var}`, or `[package.metadata.android.signing.release]`"
            )),
        },
    }
}

/// Where cargo-apk keeps the debug keystore: in the Android user home `env` names, or in `.android` under `home`.
fn debug_keystore(env: &dyn Fn(&str) -> Option<String>, home: Option<PathBuf>) -> Option<PathBuf> {
    let user_home = env("ANDROID_SDK_HOME")
        .map(|sdk_home| PathBuf::from(sdk_home).join(".android"))
        .or_else(|| env("ANDROID_USER_HOME").map(PathBuf::from))
        .or_else(|| Some(home?.join(".android")))?;
    Some(user_home.join("debug.keystore"))
}

/// The highest version among `names`, the entries of the SDK's `build-tools` directory, compared number by number with a release above its previews.
fn highest_build_tools(names: impl IntoIterator<Item = String>) -> Option<String> {
    names
        .into_iter()
        .filter(|name| name.starts_with(|c: char| c.is_ascii_digit()))
        .max_by_key(|name| {
            let numbers: Vec<u32> = name
                .split(['.', '-'])
                .map_while(|part| part.parse().ok())
                .collect();
            (numbers, !name.contains('-'))
        })
}

fn build_tools_dir(sdk_root: &Path) -> Result<PathBuf, String> {
    let dir = sdk_root.join("build-tools");
    let names = std::fs::read_dir(&dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok());
    let version = highest_build_tools(names)
        .ok_or_else(|| format!("no build-tools are installed in {}", dir.display()))?;
    Ok(dir.join(version))
}

/// Whether `name` is a file a JAR signature wrote, which no longer matches once the APK's contents change.
fn is_signature_entry(name: &str) -> bool {
    let Some(file) = name.strip_prefix("META-INF/") else {
        return false;
    };
    let upper = file.to_ascii_uppercase();
    !file.contains('/')
        && (upper == "MANIFEST.MF"
            || [".SF", ".RSA", ".DSA", ".EC"]
                .iter()
                .any(|extension| upper.ends_with(extension)))
}

/// Copies the APK read from `apk` into `out` with `dex` as its `classes.dex`, every other entry compressed as it was, and its signature files left out.
fn write_with_dex<R: Read + Seek, W: Write + Seek>(
    apk: R,
    out: W,
    dex: &[u8],
) -> zip::result::ZipResult<()> {
    let mut archive = ZipArchive::new(apk)?;
    let mut writer = ZipWriter::new(out);
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index)?;
        let name = entry.name()?;
        if name != DEX_ENTRY && !is_signature_entry(&name) {
            writer.raw_copy_file(entry)?;
        }
    }
    writer.start_file(
        DEX_ENTRY,
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )?;
    writer.write_all(dex)?;
    writer.finish()?;
    Ok(())
}

fn run_tool(cmd: &mut Command) -> Result<(), String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let status = cmd
        .status()
        .map_err(|e| format!("could not run {program}: {e}"))?;
    match status.success() {
        true => Ok(()),
        false => Err(format!("{program} failed ({status})")),
    }
}

/// Adds [`TELAR_ACTIVITY_DEX`] to the APK cargo-apk built at `apk`, then aligns it and signs it again with the keystore cargo-apk signed it with.
fn add_telar_activity(
    resolved: &ResolvedPackage,
    apk: &Path,
    profile: ApkProfile,
) -> Result<(), String> {
    let sdk_root = android_sdk_root().ok_or("neither ANDROID_HOME nor ANDROID_SDK_ROOT is set")?;
    let tools = build_tools_dir(&sdk_root)?;
    let env = android_env()?;
    let no_signing = BTreeMap::new();
    let signing = android_metadata(resolved).map_or(&no_signing, |android| &android.signing);
    let keystore = apk_keystore(
        profile,
        &env,
        signing,
        &resolved.package_dir,
        debug_keystore(&env, std::env::home_dir()),
    )?;

    let built =
        std::fs::File::open(apk).map_err(|e| format!("cannot read {}: {e}", apk.display()))?;
    let mut unaligned = tempfile::Builder::new()
        .suffix(".apk")
        .tempfile_in(apk.parent().unwrap_or(Path::new(".")))
        .map_err(|e| format!("cannot write beside {}: {e}", apk.display()))?;
    write_with_dex(built, unaligned.as_file_mut(), TELAR_ACTIVITY_DEX)
        .map_err(|e| format!("cannot add {DEX_ENTRY} to {}: {e}", apk.display()))?;

    run_tool(
        Command::new(tools.join(ZIPALIGN))
            .args(["-f", "-p", "4"])
            .arg(unaligned.path())
            .arg(apk),
    )?;
    run_tool(
        Command::new(tools.join(APKSIGNER))
            .arg("sign")
            .arg("--ks")
            .arg(&keystore.path)
            .arg("--ks-pass")
            .arg(format!("env:{KEYSTORE_PASSWORD_VAR}"))
            .env(KEYSTORE_PASSWORD_VAR, &keystore.password)
            .arg(apk),
    )
}

fn is_keystore_path_key(key: &str) -> bool {
    key.starts_with("CARGO_APK_") && key.ends_with("_KEYSTORE")
}

fn dotenv_entries(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join(".env");
    let entries = match dotenvy::from_path_iter(&path) {
        Ok(entries) => entries,
        Err(e) if e.not_found() => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    entries
        .map(|entry| {
            let (key, value) = entry.map_err(|e| format!("invalid {}: {e}", path.display()))?;
            let value = if is_keystore_path_key(&key) && !value.is_empty() {
                root.join(&value).to_string_lossy().into_owned()
            } else {
                value
            };
            Ok((key, value))
        })
        .collect()
}

fn workspace_dotenv() -> Result<Vec<(String, String)>, String> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let root = telar_project::find_workspace_root(&cwd).unwrap_or(cwd);
    dotenv_entries(&root)
}

fn load_dotenv(cmd: &mut Command) -> Result<(), String> {
    for (key, value) in workspace_dotenv()? {
        // Explicit env wins over .env: only set keys absent from the calling environment.
        if std::env::var_os(&key).is_none() {
            cmd.env(key, value);
        }
    }
    Ok(())
}

/// The environment [`load_dotenv`] gives cargo-apk: this process's, with the workspace's `.env` filling in what it leaves unset.
fn android_env() -> Result<impl Fn(&str) -> Option<String>, String> {
    let entries = workspace_dotenv()?;
    Ok(move |key: &str| match std::env::var_os(key) {
        Some(value) => value.into_string().ok(),
        None => entries
            .iter()
            .find(|(entry, _)| entry == key)
            .map(|(_, value)| value.clone()),
    })
}

/// Compiles the package's library for Android with its diagnostics mapped onto the `.rsx`, packages the APK from that build, and adds [`TELAR_ACTIVITY`] to it; exits with the failure when any step fails, and before the first when the package does not declare that activity, names another application or installs on an Android it does not run on.
///
/// Two build steps because `cargo apk build` takes no `--message-format`: `cargo apk --` runs the same build under the same NDK environment and reports it as JSON, and the packaging then finds every unit fresh.
pub(crate) fn build_apk(resolved: &ResolvedPackage, cargo_args: &[String], config: &TelarSection) {
    let android = android_metadata(resolved);
    let problems: Vec<String> = [
        check_package_id(&resolved.name, android, config),
        check_oldest_android(&resolved.name, android),
        check_telar_activity(&resolved.name, android),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    if !problems.is_empty() {
        for problem in problems {
            eprintln!("[cargo-telar] {problem}");
        }
        std::process::exit(1);
    }
    let mut compile_args = ["apk", "--", "build", "--lib"].map(String::from).to_vec();
    compile_args.extend_from_slice(cargo_args);
    with_json_messages(&mut compile_args);
    let (compiled, _) = build_with_diagnostics(&mut make_android_cmd(compile_args, config));
    if !compiled {
        std::process::exit(1);
    }
    let mut package_args = ["apk", "build", "--lib"].map(String::from).to_vec();
    package_args.extend_from_slice(cargo_args);
    let status = make_android_cmd(package_args, config)
        // The compile before this one already reported every warning on its `.rsx`; cargo would replay them here as rustc wrote them, pointing into `.telar/`.
        .env("CARGO_BUILD_WARNINGS", "allow")
        .status()
        .unwrap_or_else(|e| {
            eprintln!("[cargo-telar] could not run cargo apk: {e}");
            std::process::exit(1);
        });
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    let apk = apk_path(resolved, cargo_args);
    if !apk.exists() {
        eprintln!(
            "[cargo-telar] APK build finished but {} was not found.",
            apk.display()
        );
        std::process::exit(1);
    }
    if let Err(e) = add_telar_activity(resolved, &apk, ApkProfile::of(cargo_args)) {
        eprintln!("[cargo-telar] {e}");
        std::process::exit(1);
    }
}

fn make_android_cmd(cargo_args: Vec<String>, config: &TelarSection) -> Command {
    let ndk_root = resolve_ndk_root();
    let mut cmd = Command::new("cargo");
    cmd.args(cargo_args).env(
        RENDERER_BACKEND_VAR,
        config.backend.unwrap_or_default().as_str(),
    );
    if let Some(ndk) = ndk_root {
        cmd.env("ANDROID_NDK_ROOT", ndk);
    }
    if let Err(e) = load_dotenv(&mut cmd) {
        eprintln!("[cargo-telar] {e}");
        std::process::exit(1);
    }
    cmd
}

pub(crate) fn android_install_and_launch(args: &[String], config: &TelarSection) {
    let resolved = resolve_package(args).unwrap_or_else(|error| error.exit());
    let apk = apk_path(&resolved, args);
    let status = Command::new("adb")
        .args(["install", "-r", apk.to_str().unwrap_or_default()])
        .status()
        .expect("[cargo-telar] failed to invoke adb");
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }

    let app_id = config.known_as(&resolved.name);
    let component = format!("{app_id}/{TELAR_ACTIVITY}");
    let status = Command::new("adb")
        .args(["shell", "am", "start", "-n", &component])
        .status()
        .expect("[cargo-telar] failed to invoke adb");
    std::process::exit(status.code().unwrap_or(1));
}

pub(crate) fn android_sdk_root() -> Option<PathBuf> {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(value) = std::env::var(var)
            && !value.is_empty()
        {
            return Some(PathBuf::from(value));
        }
    }
    None
}

pub(crate) fn installed_android_platforms(sdk_root: &Path) -> Vec<u32> {
    let mut versions: Vec<u32> = std::fs::read_dir(sdk_root.join("platforms"))
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name();
            name.to_str()?.strip_prefix("android-")?.parse::<u32>().ok()
        })
        .collect();
    versions.sort_unstable();
    versions
}

pub(crate) fn build_android_package(cargo_args: Vec<String>, config: TelarSection) -> ! {
    let (_android, rest) = split_android_flag(cargo_args);
    let resolved = resolve_package(&rest).unwrap_or_else(|error| error.exit());
    build_apk(&resolved, &rest, &config);
    if let Some(note) = unnamed_app_note(&config, &resolved.name) {
        eprintln!("{note}");
    }

    let apk = apk_path(&resolved, &rest);
    let dist_dir = package_dist_dir(&resolved.workspace_root, &resolved.name);
    let _ = std::fs::create_dir_all(&dist_dir);
    let dest = dist_dir.join(apk.file_name().unwrap_or_default());
    if let Err(e) = std::fs::copy(&apk, &dest) {
        eprintln!("[cargo-telar] Built APK but failed to copy into dist: {e}");
        std::process::exit(1);
    }
    eprintln!("[cargo-telar] Packaged APK at {}", dest.display());
    if let Some(notice) = copy_icon_notice(
        &resolved.package_dir,
        &apk_notice_path(&dist_dir, &resolved.name.clone()),
    ) {
        eprintln!(
            "[cargo-telar] The license notice of its icons is beside it, at {}: an APK carries only the `assets` directory its manifest names, so ship the notice with it or show it in the app.",
            notice.display()
        );
    }
    std::process::exit(0);
}

#[cfg(test)]
#[path = "android.test.rs"]
mod tests;
