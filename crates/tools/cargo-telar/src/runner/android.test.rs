use super::*;
use crate::runner::config::ManifestView;

fn entries_of(env: &str) -> Result<Vec<(String, String)>, String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".env"), env).unwrap();
    dotenv_entries(dir.path())
}

fn value_of(env: &str, key: &str) -> String {
    entries_of(env)
        .unwrap()
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .unwrap()
}

#[test]
fn strips_quotes_export_prefix_and_inline_comments() {
    let env = "A=\"quoted value\"\nexport B=plain # trailing\nC='single'\n# whole line\n";
    assert_eq!(value_of(env, "A"), "quoted value");
    assert_eq!(value_of(env, "B"), "plain");
    assert_eq!(value_of(env, "C"), "single");
}

#[test]
fn a_value_naming_an_existing_directory_stays_literal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("android")).unwrap();
    std::fs::write(
        dir.path().join(".env"),
        "CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android\nEMPTY=\nDOT=.\n",
    )
    .unwrap();
    let entries = dotenv_entries(dir.path()).unwrap();
    assert!(entries.contains(&(
        "CARGO_APK_RELEASE_KEYSTORE_PASSWORD".to_string(),
        "android".to_string()
    )));
    assert!(entries.contains(&("EMPTY".to_string(), String::new())));
    assert!(entries.contains(&("DOT".to_string(), ".".to_string())));
}

#[test]
fn the_keystore_path_is_resolved_against_the_workspace_root() {
    let dir = tempfile::tempdir().unwrap();
    let absolute = dir.path().join("abs").join("dev.keystore");
    std::fs::write(
        dir.path().join(".env"),
        format!(
            "CARGO_APK_RELEASE_KEYSTORE=release.keystore\nCARGO_APK_DEV_KEYSTORE='{}'\n",
            absolute.display()
        ),
    )
    .unwrap();
    let entries = dotenv_entries(dir.path()).unwrap();
    let release = dir.path().join("release.keystore");
    assert!(entries.contains(&(
        "CARGO_APK_RELEASE_KEYSTORE".to_string(),
        release.to_string_lossy().into_owned()
    )));
    assert!(entries.contains(&(
        "CARGO_APK_DEV_KEYSTORE".to_string(),
        absolute.to_string_lossy().into_owned()
    )));
}

#[test]
fn a_missing_env_file_is_no_entries() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(dotenv_entries(dir.path()), Ok(Vec::new()));
}

#[test]
fn an_unreadable_env_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".env")).unwrap();
    let error = dotenv_entries(dir.path()).unwrap_err();
    assert!(error.contains(".env"), "{error}");
}

#[test]
fn a_malformed_env_file_is_an_error() {
    let error = entries_of("GOOD=1\n=oops\n").unwrap_err();
    assert!(error.contains(".env"), "{error}");
}

fn android_metadata_of(tables: &str) -> AndroidMetadata {
    let manifest = format!("[package]\nname = \"app\"\n\n{tables}");
    toml::from_str::<ManifestView>(&manifest)
        .unwrap()
        .package
        .unwrap()
        .metadata
        .unwrap()
        .android
        .unwrap()
}

#[test]
fn an_app_installs_on_the_oldest_android_it_runs_on_and_on_newer_ones() {
    for tables in [
        android_sdk_metadata(),
        "[package.metadata.android.sdk]\nmin_sdk_version = 33\n".to_string(),
    ] {
        let android = android_metadata_of(&tables);
        assert_eq!(
            check_oldest_android("app", Some(&android)),
            Ok(()),
            "{tables}"
        );
    }
}

#[test]
fn a_minimum_older_than_that_or_none_is_told_what_to_write() {
    let older = android_metadata_of("[package.metadata.android.sdk]\nmin_sdk_version = 24\n");
    let silent = android_metadata_of("[package.metadata.android.sdk]\ntarget_sdk_version = 36\n");
    for android in [None, Some(&older), Some(&silent)] {
        let error = check_oldest_android("app", android).unwrap_err();
        assert!(error.contains("`app`"), "{error}");
        assert!(error.contains(&android_sdk_metadata()), "{error}");
    }
}

#[test]
fn the_tables_the_check_asks_for_pass_it() {
    let android = android_metadata_of(&telar_activity_metadata());
    assert_eq!(check_telar_activity("app", Some(&android)), Ok(()));
}

#[test]
fn a_package_without_android_metadata_is_told_every_key() {
    let error = check_telar_activity("app", None).unwrap_err();
    assert!(error.contains("`app`"), "{error}");
    assert!(error.contains("has_code = true"), "{error}");
    assert!(
        error.contains("name = \"dev.telar.TelarActivity\""),
        "{error}"
    );
    assert!(error.contains("launch_mode = \"singleTop\""), "{error}");
}

#[test]
fn a_key_missing_or_another_activity_fails_the_check() {
    for tables in [
        "[package.metadata.android.application]\nhas_code = true\n",
        "[package.metadata.android.application.activity]\nname = \"dev.telar.TelarActivity\"\nlaunch_mode = \"singleTop\"\n",
        "[package.metadata.android.application]\nhas_code = true\n\n[package.metadata.android.application.activity]\nname = \"dev.telar.TelarActivity\"\n",
        "[package.metadata.android.application]\nhas_code = true\n\n[package.metadata.android.application.activity]\nname = \"android.app.NativeActivity\"\nlaunch_mode = \"singleTop\"\n",
    ] {
        let android = android_metadata_of(tables);
        assert!(
            check_telar_activity("app", Some(&android)).is_err(),
            "{tables}"
        );
    }
}

fn telar_naming(app_id: Option<&str>) -> TelarSection {
    TelarSection {
        app_id: app_id.map(|id| AppId::parse(id).unwrap()),
        ..TelarSection::default()
    }
}

#[test]
fn the_apk_is_named_as_the_application_is() {
    for app_id in [Some("org.example.Notes"), None] {
        let config = telar_naming(app_id);
        let tables = package_id_metadata(&config.known_as("my-app"));
        let android = android_metadata_of(&tables);
        assert_eq!(
            check_package_id("my-app", Some(&android), &config),
            Ok(()),
            "{tables}"
        );
    }
}

#[test]
fn an_apk_named_otherwise_or_not_at_all_is_told_the_key_to_change() {
    let named = telar_naming(Some("org.example.Notes"));
    let other =
        android_metadata_of("[package.metadata.android]\npackage = \"org.example.Other\"\n");
    for android in [None, Some(&other)] {
        let error = check_package_id("notes", android, &named).unwrap_err();
        assert!(error.contains("Cargo.toml"), "{error}");
        assert!(error.contains("package = \"org.example.Notes\""), "{error}");
    }

    let error = check_package_id("notes", Some(&other), &telar_naming(None)).unwrap_err();
    assert!(error.contains("telar.toml"), "{error}");
    assert!(error.contains("app_id = \"org.example.Other\""), "{error}");
}

#[test]
fn an_id_android_takes_no_apk_under_is_refused() {
    let config = telar_naming(Some("org.example.my-app"));
    let error = check_package_id("my-app", None, &config).unwrap_err();
    assert!(error.contains("`org.example.my-app`"), "{error}");
    assert!(error.contains("telar.toml"), "{error}");
}

#[test]
fn only_the_release_flag_makes_a_release_apk() {
    let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    assert_eq!(ApkProfile::of(&args(&["--release"])), ApkProfile::Release);
    assert_eq!(ApkProfile::of(&args(&["-p", "app"])), ApkProfile::Dev);
    assert_eq!(ApkProfile::Dev.target_subdir(), "debug");
    assert_eq!(ApkProfile::Release.target_subdir(), "release");
}

fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    move |key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn keystore(path: &str, password: &str) -> Keystore {
    Keystore {
        path: PathBuf::from(path),
        password: password.to_string(),
    }
}

fn release_signing() -> BTreeMap<String, AndroidSigning> {
    BTreeMap::from([(
        "release".to_string(),
        AndroidSigning {
            path: PathBuf::from("keys/release.keystore"),
            keystore_password: "from-metadata".to_string(),
        },
    )])
}

#[test]
fn the_profile_keystore_named_in_the_environment_signs_first() {
    let env = env_of(&[
        ("CARGO_APK_RELEASE_KEYSTORE", "/keys/env.keystore"),
        ("CARGO_APK_RELEASE_KEYSTORE_PASSWORD", "secret"),
    ]);
    let chosen = apk_keystore(
        ApkProfile::Release,
        &env,
        &release_signing(),
        Path::new("/app"),
        None,
    );
    assert_eq!(chosen, Ok(keystore("/keys/env.keystore", "secret")));
}

#[test]
fn a_dev_keystore_named_without_a_password_takes_the_default_one() {
    let env = env_of(&[("CARGO_APK_DEV_KEYSTORE", "/keys/dev.keystore")]);
    let chosen = apk_keystore(
        ApkProfile::Dev,
        &env,
        &BTreeMap::new(),
        Path::new("/app"),
        None,
    );
    assert_eq!(chosen, Ok(keystore("/keys/dev.keystore", "android")));
}

#[test]
fn a_release_keystore_named_without_a_password_is_an_error() {
    let env = env_of(&[("CARGO_APK_RELEASE_KEYSTORE", "/keys/release.keystore")]);
    let error = apk_keystore(
        ApkProfile::Release,
        &env,
        &release_signing(),
        Path::new("/app"),
        None,
    )
    .unwrap_err();
    assert!(
        error.contains("CARGO_APK_RELEASE_KEYSTORE_PASSWORD"),
        "{error}"
    );
}

#[test]
fn the_signing_metadata_is_read_against_the_package_directory() {
    let chosen = apk_keystore(
        ApkProfile::Release,
        &env_of(&[("CARGO_APK_DEV_KEYSTORE", "/keys/dev.keystore")]),
        &release_signing(),
        Path::new("/app"),
        None,
    );
    assert_eq!(
        chosen,
        Ok(keystore("/app/keys/release.keystore", "from-metadata"))
    );
}

#[test]
fn a_dev_build_with_no_keystore_named_signs_with_the_debug_one() {
    let chosen = apk_keystore(
        ApkProfile::Dev,
        &env_of(&[]),
        &release_signing(),
        Path::new("/app"),
        Some(PathBuf::from("/home/me/.android/debug.keystore")),
    );
    assert_eq!(
        chosen,
        Ok(keystore("/home/me/.android/debug.keystore", "android"))
    );
}

#[test]
fn a_release_build_with_no_keystore_named_is_an_error() {
    let error = apk_keystore(
        ApkProfile::Release,
        &env_of(&[]),
        &BTreeMap::new(),
        Path::new("/app"),
        Some(PathBuf::from("/home/me/.android/debug.keystore")),
    )
    .unwrap_err();
    assert!(error.contains("CARGO_APK_RELEASE_KEYSTORE"), "{error}");
    assert!(error.contains("signing.release"), "{error}");
}

#[test]
fn the_debug_keystore_lives_in_the_android_user_home() {
    let home = || Some(PathBuf::from("/home/me"));
    assert_eq!(
        debug_keystore(&env_of(&[]), home()),
        Some(PathBuf::from("/home/me/.android/debug.keystore"))
    );
    assert_eq!(
        debug_keystore(&env_of(&[("ANDROID_USER_HOME", "/android")]), home()),
        Some(PathBuf::from("/android/debug.keystore"))
    );
    assert_eq!(
        debug_keystore(
            &env_of(&[
                ("ANDROID_SDK_HOME", "/sdk"),
                ("ANDROID_USER_HOME", "/android")
            ]),
            home()
        ),
        Some(PathBuf::from("/sdk/.android/debug.keystore"))
    );
    assert_eq!(debug_keystore(&env_of(&[]), None), None);
}

#[test]
fn the_highest_build_tools_are_compared_by_number() {
    let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    assert_eq!(
        highest_build_tools(names(&["9.0.0", "35.0.0", "34.0.1"])),
        Some("35.0.0".to_string())
    );
    assert_eq!(
        highest_build_tools(names(&["36.0.0-rc1", "35.0.0", "36.0.0"])),
        Some("36.0.0".to_string())
    );
    assert_eq!(
        highest_build_tools(names(&["36.0.0-rc1", "35.0.0"])),
        Some("36.0.0-rc1".to_string())
    );
    assert_eq!(highest_build_tools(names(&["debian", ".tmp"])), None);
}

#[test]
fn only_the_files_of_a_jar_signature_are_signature_entries() {
    for name in [
        "META-INF/MANIFEST.MF",
        "META-INF/CERT.SF",
        "META-INF/CERT.RSA",
        "META-INF/ANDROIDD.DSA",
        "META-INF/key.ec",
    ] {
        assert!(is_signature_entry(name), "{name}");
    }
    for name in [
        "META-INF/services/app.Service",
        "META-INF/version.txt",
        "assets/CERT.SF",
        "AndroidManifest.xml",
    ] {
        assert!(!is_signature_entry(name), "{name}");
    }
}

fn zip_of(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, contents, method) in entries {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(*method),
            )
            .unwrap();
        writer.write_all(contents).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn the_dex_replaces_any_earlier_one_and_the_signature_goes() {
    let apk = zip_of(&[
        (
            "AndroidManifest.xml",
            b"manifest",
            CompressionMethod::Deflated,
        ),
        (
            "lib/arm64-v8a/libapp.so",
            b"library",
            CompressionMethod::Stored,
        ),
        ("classes.dex", b"stale", CompressionMethod::Deflated),
        (
            "META-INF/MANIFEST.MF",
            b"digests",
            CompressionMethod::Deflated,
        ),
        ("META-INF/CERT.SF", b"signed", CompressionMethod::Deflated),
        (
            "META-INF/CERT.RSA",
            b"certificate",
            CompressionMethod::Deflated,
        ),
        (
            "META-INF/services/app.Service",
            b"service",
            CompressionMethod::Deflated,
        ),
    ]);
    let mut out = std::io::Cursor::new(Vec::new());
    write_with_dex(std::io::Cursor::new(apk), &mut out, b"dex").unwrap();

    let mut archive = ZipArchive::new(std::io::Cursor::new(out.into_inner())).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "AndroidManifest.xml",
            "lib/arm64-v8a/libapp.so",
            "META-INF/services/app.Service",
            "classes.dex",
        ]
    );
    let read = |archive: &mut ZipArchive<_>, name: &str| {
        let mut contents = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut contents)
            .unwrap();
        contents
    };
    assert_eq!(read(&mut archive, "classes.dex"), b"dex");
    assert_eq!(read(&mut archive, "lib/arm64-v8a/libapp.so"), b"library");
    assert_eq!(
        archive
            .by_name("lib/arm64-v8a/libapp.so")
            .unwrap()
            .compression(),
        CompressionMethod::Stored
    );
}

#[test]
fn the_embedded_dex_is_of_a_format_the_oldest_android_loads() {
    assert_eq!(OLDEST_ANDROID, 26);
    assert_eq!(&TELAR_ACTIVITY_DEX[..8], b"dex\n038\0");
}

#[test]
fn the_embedded_dex_holds_the_telar_activity() {
    let descriptor = format!("L{};", TELAR_ACTIVITY.replace('.', "/"));
    assert!(
        TELAR_ACTIVITY_DEX
            .windows(descriptor.len())
            .any(|window| window == descriptor.as_bytes()),
        "{descriptor}"
    );
}
