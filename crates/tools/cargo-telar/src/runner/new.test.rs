use super::*;
use geometry_core::Color;
use theme_core::{ThemeTokens, contrast_shortfalls};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cargo_telar_new_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn generated_manifest(target: Target) -> toml::Table {
    toml::from_str(&manifest(
        "my-app",
        target,
        WebRenderer::default(),
        &TelarSource::Registry,
    ))
    .expect("generated manifest is not valid TOML")
}

#[test]
fn the_gitignore_covers_the_generated_telar_directory_at_any_depth() {
    let files = scaffold_files(
        "my-app",
        Target::Web,
        WebRenderer::default(),
        &TelarSource::Registry,
    );
    let (_, gitignore) = files
        .iter()
        .find(|(path, _)| *path == ".gitignore")
        .expect("a .gitignore is scaffolded");
    assert!(
        gitignore.lines().any(|line| line == ".telar/"),
        "`app!` also writes `src/.telar/`, which a root-anchored `/.telar` leaves tracked: {gitignore:?}"
    );
}

#[test]
fn every_target_writes_itself_as_the_default_feature() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let manifest = generated_manifest(target);
        let features = manifest["features"].as_table().expect("features table");
        let default = features["default"].as_array().expect("default array");
        assert_eq!(
            default[0].as_str(),
            Some(target.feature(WebRenderer::default())),
            "default does not name the chosen target"
        );
        // Every target stays one word away, whichever one the project started on.
        for name in ["desktop", "tui", "web", "android"] {
            assert!(features.contains_key(name), "`{name}` is missing");
        }
    }
}

#[test]
fn the_telar_dependency_names_no_target_of_its_own() {
    let manifest = generated_manifest(Target::Tui);
    let telar = &manifest["dependencies"]["telar"];
    assert_eq!(telar["default-features"].as_bool(), Some(false));
    let features: Vec<_> = telar["features"]
        .as_array()
        .expect("features array")
        .iter()
        .filter_map(|f| f.as_str())
        .collect();
    for target in ["desktop", "tui", "web", "android"] {
        assert!(
            !features.contains(&target),
            "`{target}` belongs under [features], not on the dependency"
        );
    }
}

#[test]
fn the_catalog_is_its_own_dependency_with_no_group_named() {
    let manifest = generated_manifest(Target::Desktop);
    let dependencies = &manifest["dependencies"];
    let telar_features: Vec<_> = dependencies["telar"]["features"]
        .as_array()
        .expect("features array")
        .iter()
        .filter_map(|f| f.as_str())
        .collect();
    assert_eq!(telar_features, ["runtime"]);
    let components = &dependencies["telar-components"];
    assert_eq!(
        components["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(components["default-features"].as_bool(), Some(false));
    assert!(
        components.get("features").is_none(),
        "the scaffold's page draws only buttons, which every build of the catalog has"
    );
}

/// `cargo telar dev` and `cargo telar preview` turn the overlay on only for a package that declares it, so a new project that did not would start its first dev session without one.
#[test]
fn the_devtools_are_an_optional_dependency_dev_sessions_turn_on() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let dir = temp_dir(&format!("devtools_{}", target_name(target)));
        std::fs::write(
            dir.join("Cargo.toml"),
            manifest(
                "my-app",
                target,
                WebRenderer::default(),
                &TelarSource::Registry,
            ),
        )
        .unwrap();
        let declared =
            telar_project::declares_tooling_dependency(&dir, telar_project::DEVTOOLS_PACKAGE);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(declared, "{}", target_name(target));
    }
    let manifest = generated_manifest(Target::Desktop);
    assert_eq!(
        manifest["dependencies"]["telar-devtools"]["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION")),
        "plugins share the workspace version in lockstep"
    );
}

/// `cargo telar preview` turns the workshop on only for a package that declares it, and `cargo telar doctor` points at the same dependency.
#[test]
fn the_workshop_is_an_optional_dependency_previews_turn_on() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let dir = temp_dir(&format!("workshop_{}", target_name(target)));
        std::fs::write(
            dir.join("Cargo.toml"),
            manifest(
                "my-app",
                target,
                WebRenderer::default(),
                &TelarSource::Registry,
            ),
        )
        .unwrap();
        let declared =
            telar_project::declares_tooling_dependency(&dir, telar_project::WORKSHOP_PACKAGE);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(declared, "{}", target_name(target));
    }
    let manifest = generated_manifest(Target::Desktop);
    assert_eq!(
        manifest["dependencies"]["telar-workshop"]["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn every_rsx_file_sees_the_catalog() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let config = toml::from_str::<toml::Table>(&config("my-app", target))
            .expect("generated telar.toml is not valid TOML");
        assert_eq!(
            config["telar"]["prelude"].as_array().map(Vec::as_slice),
            Some([toml::Value::from("telar_components")].as_slice())
        );
    }
}

#[test]
fn the_generated_config_parses() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        toml::from_str::<toml::Table>(&config("my-app", target))
            .expect("generated telar.toml is not valid TOML");
    }
}

#[test]
fn a_name_that_would_not_compile_is_refused() {
    assert!(
        validate_name("my-app").is_ok(),
        "a hyphen is fine in a crate name"
    );
    assert!(
        validate_name("my_app2").is_ok(),
        "and so are underscores and digits"
    );
    assert!(
        validate_name("").is_err(),
        "an empty name is not a crate name"
    );
    assert!(
        validate_name("2fast").is_err(),
        "a leading digit is not a Rust identifier"
    );
    assert!(validate_name("my app").is_err(), "a space is not allowed");
    assert!(validate_name("my.app").is_err(), "nor is a dot");
}

#[test]
fn every_tooling_feature_is_named_where_the_lockfile_sees_it() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let manifest = generated_manifest(target);
        let features = manifest["features"].as_table().expect("features table");
        let tooling: Vec<_> = features["tooling"]
            .as_array()
            .expect("tooling array")
            .iter()
            .filter_map(|f| f.as_str())
            .collect();
        assert_eq!(tooling, crate::runner::config::TOOLING_FEATURES);
        assert!(
            !features["default"]
                .as_array()
                .expect("default array")
                .iter()
                .any(|f| f.as_str() == Some("tooling")),
            "`tooling` exists for the lockfile, never for a build"
        );
    }
}

#[test]
fn a_web_project_starts_on_the_document_renderer() {
    let manifest = toml::from_str::<toml::Table>(&manifest(
        "my-app",
        Target::Web,
        WebRenderer::Dom,
        &TelarSource::Registry,
    ))
    .expect("generated manifest is not valid TOML");
    let features = manifest["features"].as_table().expect("features table");
    let default = features["default"].as_array().expect("default array");
    assert_eq!(default[0].as_str(), Some("web-dom"));
    assert!(
        features.contains_key("web-dom"),
        "`web-dom` needs its own entry, whichever renderer is the default"
    );
}

#[test]
fn the_canvas_renderer_writes_web_as_the_default() {
    let manifest = toml::from_str::<toml::Table>(&manifest(
        "my-app",
        Target::Web,
        WebRenderer::Canvas,
        &TelarSource::Registry,
    ))
    .expect("generated manifest is not valid TOML");
    let features = manifest["features"].as_table().expect("features table");
    let default = features["default"].as_array().expect("default array");
    assert_eq!(default[0].as_str(), Some("web"));
}

#[test]
fn only_the_web_target_gets_a_profile_web() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let manifest = generated_manifest(target);
        let has_profile_web = manifest
            .get("profile")
            .and_then(|p| p.as_table())
            .is_some_and(|p| p.contains_key("web"));
        assert_eq!(
            has_profile_web,
            target == Target::Web,
            "[profile.web] should exist for a web target only"
        );
    }
}

#[test]
fn profile_web_matches_the_one_release_web_builds_are_checked_against() {
    let manifest = generated_manifest(Target::Web);
    let profile = manifest["profile"]["web"]
        .as_table()
        .expect("[profile.web] table");
    assert_eq!(profile["inherits"].as_str(), Some("release"));
    assert_eq!(profile["opt-level"].as_str(), Some("z"));
    assert_eq!(profile["panic"].as_str(), Some("abort"));
}

#[test]
fn init_scaffolds_into_a_directory_that_already_has_unrelated_files() {
    let dir = temp_dir("init_nonempty");
    std::fs::write(dir.join("README.md"), "hello\n").unwrap();
    std::fs::create_dir_all(dir.join(".git")).unwrap();

    let files = scaffold_files(
        "my-app",
        Target::Desktop,
        WebRenderer::default(),
        &TelarSource::Registry,
    );
    assert!(
        conflicts_in(&dir, &files).is_empty(),
        "an unrelated README and .git should never conflict with the scaffold"
    );
    write_all(&dir, &files);
    assert!(dir.join("Cargo.toml").exists());
    assert!(dir.join("README.md").exists(), "unrelated file is kept");
}

#[test]
fn init_refuses_to_overwrite_a_file_it_would_itself_write() {
    let dir = temp_dir("init_conflict");
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"other\"\n").unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "// mine\n").unwrap();

    let files = scaffold_files(
        "my-app",
        Target::Desktop,
        WebRenderer::default(),
        &TelarSource::Registry,
    );
    let conflicts = conflicts_in(&dir, &files);
    assert!(conflicts.contains(&"Cargo.toml"));
    assert!(conflicts.contains(&"src/lib.rs"));
    assert!(
        !conflicts.contains(&"telar.toml"),
        "a file that is not there yet is not a conflict"
    );

    let original = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert_eq!(
        original, "[package]\nname = \"other\"\n",
        "an existing Cargo.toml is refused, never merged or overwritten"
    );
}

#[test]
fn init_derives_the_package_name_from_the_current_directory_when_the_path_is_a_dot() {
    let name = name_from_path(Path::new("."), || Some(PathBuf::from("/wherever/my-app")));
    assert_eq!(name.as_deref(), Some("my-app"));
}

#[test]
fn a_real_path_names_itself_without_asking_for_the_current_directory() {
    let name = name_from_path(Path::new("projects/my-app"), || {
        panic!("a non-dot path should never need the current directory")
    });
    assert_eq!(name.as_deref(), Some("my-app"));
}

/// A library published with cargo's default file list ships no `.telar/`, and a crate no build can compile; the scaffold has to start with the list `cargo telar package` checks against.
#[test]
fn a_library_scaffold_includes_the_artifact_it_ships() {
    let files = library_files("my-kit", &TelarSource::Registry);
    let manifest = files
        .iter()
        .find(|(path, _)| *path == "Cargo.toml")
        .map(|(_, content)| toml::from_str::<toml::Table>(content).expect("valid TOML"))
        .expect("a Cargo.toml is scaffolded");
    let include: Vec<&str> = manifest["package"]["include"]
        .as_array()
        .expect("an include list")
        .iter()
        .filter_map(|entry| entry.as_str())
        .collect();
    assert_eq!(include, telar_project::library_include());
    assert_eq!(
        manifest["dependencies"]["telar"]["version"].as_str(),
        Some(concat!("=", env!("CARGO_PKG_VERSION"))),
        "a library's artifact is accepted only by the telar it was transpiled for"
    );
}

/// Without the macro `cargo telar test` has no test to run in a library, and refuses the run.
#[test]
fn a_library_scaffold_has_its_previews_tested() {
    let files = library_files("my-kit", &TelarSource::Registry);
    let lib_rs = files
        .iter()
        .find(|(path, _)| *path == "src/lib.rs")
        .map(|(_, content)| content.as_str())
        .expect("a src/lib.rs is scaffolded");
    assert_eq!(lib_rs.matches("telar::library_previews!();").count(), 1);
}

#[test]
fn a_library_scaffold_declares_itself_a_library_and_transpiles() {
    let dir = temp_dir("library");
    let files = library_files("my-kit", &TelarSource::Registry);
    write_all(&dir, &files);
    let manifest =
        telar_project::TelarManifest::load(&dir).expect("the scaffolded telar.toml parses");
    let transpiled = super::super::transpile::transpile_package(
        &dir,
        &telar_project::ArtifactWriter::for_this_build("test", env!("CARGO_PKG_VERSION")),
    )
    .clean;
    let index = telar_project::read_build_index(&dir, telar_project::BuildFlavor::Plain);
    let _ = std::fs::remove_dir_all(&dir);

    assert!(manifest.telar.library);
    assert!(transpiled, "the scaffolded component transpiles");
    assert_eq!(index.expect("a Plain index").entries.len(), 1);
}

/// One telar crate left on the registry would bring a second telar into the graph.
#[test]
fn a_project_on_a_checkout_takes_every_telar_crate_by_path() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let source = TelarSource::new(Some(repository), &temp_dir("checkout")).unwrap();
    let application = manifest("my-app", Target::Desktop, WebRenderer::default(), &source);
    let library = library_manifest("my-kit", &source);
    for manifest in [application, library] {
        let manifest: toml::Table = toml::from_str(&manifest).expect("valid TOML");
        let dependencies = manifest["dependencies"].as_table().unwrap();
        assert!(!dependencies.is_empty());
        for (name, dependency) in dependencies {
            assert!(dependency.get("path").is_some(), "{name}: {dependency}");
        }
    }
}

#[test]
fn a_library_takes_no_target() {
    use clap::Parser;
    let parse = |args: &[&str]| {
        super::super::cli::Cli::try_parse_from(
            std::iter::once("cargo-telar").chain(args.iter().copied()),
        )
    };
    assert!(parse(&["new", "kit", "--lib"]).is_ok());
    assert!(parse(&["new", "kit", "--lib", "--target", "web"]).is_err());
    assert!(parse(&["init", "--lib"]).is_ok());
}

fn scaffold_theme() -> String {
    scaffold_files(
        "my-app",
        Target::Web,
        WebRenderer::default(),
        &TelarSource::Registry,
    )
    .into_iter()
    .find(|(path, _)| *path == "src/theme.rs")
    .map(|(_, source)| source)
    .expect("the scaffold writes src/theme.rs")
}

fn theme_color(source: &str, mode: &str, field: &str) -> Color {
    let start = source
        .find(&format!("pub fn {mode}() -> Self"))
        .expect("the theme defines the mode");
    let body = &source[start..];
    let body = &body[..body.find("\n    }\n").expect("the mode ends")];
    let value = body
        .lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{field}: ")))
        .expect("the mode sets the field")
        .trim_end_matches(',');
    if value == "Color::WHITE" {
        return Color::WHITE;
    }
    let channels: Vec<f32> = value
        .strip_prefix("Color::rgba(")
        .and_then(|args| args.strip_suffix(')'))
        .expect("the field is a literal Color::rgba")
        .split(',')
        .map(|channel| channel.trim().parse().expect("a number"))
        .collect();
    let [r, g, b, a] = channels[..] else {
        panic!("{field} has {} channels, not four", channels.len());
    };
    Color::rgba(r, g, b, a)
}

/// One mode of the scaffold's theme, read back from the source it writes: every color the scaffold sets answers its token, and the rest follow from them as they do for an application's own theme.
struct ScaffoldMode {
    source: String,
    mode: &'static str,
}

impl ScaffoldMode {
    fn color(&self, field: &str) -> Color {
        theme_color(&self.source, self.mode, field)
    }
}

impl ThemeTokens for ScaffoldMode {
    fn primary(&self) -> Color {
        self.color("primary")
    }
    fn on_primary(&self) -> Color {
        self.color("on_primary")
    }
    fn surface(&self) -> Color {
        self.color("surface")
    }
    fn surface_alt(&self) -> Color {
        self.color("surface_alt")
    }
    fn border(&self) -> Color {
        self.color("border")
    }
    fn ink(&self) -> Color {
        self.color("ink")
    }
    fn muted(&self) -> Color {
        self.color("muted")
    }
    fn success(&self) -> Color {
        self.color("success")
    }
    fn warning(&self) -> Color {
        self.color("warning")
    }
    fn error(&self) -> Color {
        self.color("error")
    }
    fn on_error(&self) -> Color {
        self.color("on_error")
    }
    fn info(&self) -> Color {
        self.color("info")
    }
}

#[test]
fn the_scaffold_theme_reaches_every_minimum_of_the_contrast_table_in_both_modes() {
    let source = scaffold_theme();
    let shortfalls: Vec<String> = ["light", "dark"]
        .into_iter()
        .flat_map(|mode| {
            contrast_shortfalls(ScaffoldMode {
                source: source.clone(),
                mode,
            })
            .into_iter()
            .map(move |shortfall| format!("{mode}: {shortfall}"))
        })
        .collect();
    assert!(shortfalls.is_empty(), "{shortfalls:#?}");
}

/// `cargo telar build --target android` refuses a package whose APK would not run in telar's activity, is named as another application or installs on an Android telar does not run on, so every project starts declaring all three, whichever target it began on.
#[test]
fn every_target_declares_what_an_apk_of_it_needs() {
    for target in [Target::Desktop, Target::Tui, Target::Web, Target::Android] {
        let view: crate::runner::config::ManifestView = toml::from_str(&manifest(
            "my-app",
            target,
            WebRenderer::default(),
            &TelarSource::Registry,
        ))
        .unwrap();
        let android = view
            .package
            .and_then(|package| package.metadata)
            .and_then(|metadata| metadata.android);
        assert_eq!(
            crate::runner::android::check_telar_activity("my-app", android.as_ref()),
            Ok(()),
            "{}",
            target_name(target)
        );
        assert_eq!(
            crate::runner::android::check_oldest_android("my-app", android.as_ref()),
            Ok(()),
            "{}",
            target_name(target)
        );
        let telar = toml::from_str::<telar_project::TelarManifest>(&config("my-app", target))
            .unwrap()
            .telar;
        assert_eq!(
            crate::runner::android::check_package_id("my-app", android.as_ref(), &telar),
            Ok(()),
            "{}",
            target_name(target)
        );
    }
}
