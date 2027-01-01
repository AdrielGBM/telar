use super::{families_without_sfnt_face, font_asset_tokens};

/// A declared face reaches a native shaper embedded and answering to what the manifest said, weight range and axes included.
#[test]
fn a_declared_face_is_embedded_as_the_manifest_declared_it() {
    let font = telar_project::FontDeclaration {
        family: "Display".to_string(),
        src: "assets/Display.ttf".to_string(),
        weight: None,
        style: telar_project::FontStyleDeclaration::Italic,
        axes: [("wght".to_string(), [100.0, 900.0])].into_iter().collect(),
        display: telar_project::FontDisplay::Swap,
        size_adjust: None,
    };
    let tokens = font_asset_tokens(&font, std::path::Path::new("/pkg/assets/Display.ttf"))
        .to_string()
        .replace(' ', "");
    assert!(
        tokens.contains("include_bytes!(\"/pkg/assets/Display.ttf\")"),
        "{tokens}"
    );
    assert!(tokens.contains(".named(\"Display\")"), "{tokens}");
    assert!(
        tokens.contains("FontWeight::range(100u16,900u16)"),
        "{tokens}"
    );
    assert!(tokens.contains("FontStyle::Italic"), "{tokens}");
    assert!(
        tokens.contains("FontAxis::new([119u8,103u8,104u8,116u8],100f32,900f32)"),
        "{tokens}"
    );
}

fn declaration(family: &str, src: &str) -> telar_project::FontDeclaration {
    telar_project::FontDeclaration {
        family: family.to_string(),
        src: src.to_string(),
        weight: None,
        style: telar_project::FontStyleDeclaration::Normal,
        axes: Default::default(),
        display: Default::default(),
        size_adjust: None,
    }
}

#[test]
fn a_face_declared_without_weights_leaves_them_to_its_file() {
    let font = declaration("Display", "Display.ttf");
    let tokens = font_asset_tokens(&font, std::path::Path::new("/pkg/Display.ttf")).to_string();
    assert!(!tokens.contains("with_weight"), "{tokens}");
}

#[test]
fn a_family_shipped_only_as_woff_is_reported_once_for_a_native_shaper() {
    let fonts = [
        declaration("Web", "a.woff2"),
        declaration("Web", "b.woff"),
        declaration("Both", "c.woff2"),
        declaration("Both", "c.ttf"),
        declaration("Native", "d.otf"),
    ];

    let reported: Vec<_> = families_without_sfnt_face(&fonts).collect();

    assert_eq!(reported, ["Web"]);
}

fn package(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("telar_macros_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    root
}

fn wire(root: &std::path::Path) -> Result<Vec<super::WiredFile>, proc_macro2::TokenStream> {
    wire_with(root, &[])
}

fn wire_with(
    root: &std::path::Path,
    prelude: &[telar_project::PreludeEntry],
) -> Result<Vec<super::WiredFile>, proc_macro2::TokenStream> {
    wire_as(root, prelude, ArtifactOwner::Package)
}

fn wire_as(
    root: &std::path::Path,
    prelude: &[telar_project::PreludeEntry],
    artifact: ArtifactOwner,
) -> Result<Vec<super::WiredFile>, proc_macro2::TokenStream> {
    let telar = telar_project::TelarManifest::load(root).unwrap().telar;
    let assets = telar_project::AssetContext::load(root, &telar, "0.0.0");
    let flavor = telar_project::BuildFlavor::Plain;
    let package = super::Package {
        dir: root.to_path_buf(),
        name: "kit".to_string(),
        wiring: super::Wiring { flavor, artifact },
    };
    super::wire_sources(&package, None, prelude, &assets)
}

fn oops() -> telar_project::BuildFailure {
    let refusal = |file: &str, line: u32| telar_project::Refusal {
        source: Some(telar_project::FailedSource {
            path: file.to_string(),
            hash: Some(telar_project::content_hash(b"[view]\ntext \"oops\n")),
            broke: None,
        }),
        message: format!("src/{file}:{line}: unterminated string literal"),
    };
    telar_project::BuildFailure::new(
        &telar_project::ArtifactWriter::for_this_build("test", super::ARTIFACT_TELAR_VERSION),
        vec![refusal("home.rsx", 2), refusal("list.rsx", 2)],
    )
}

/// The macro has no transpiler, so the reason the CLI could not produce the artifact is the only thing that can tell the author what is wrong with their markup — "re-run the command" is a loop when the command is what failed.
#[test]
fn a_recorded_transpile_error_is_what_the_build_reports() {
    let root = package("reports");
    for file in ["home.rsx", "list.rsx"] {
        std::fs::write(root.join("src").join(file), "[view]\ntext \"oops\n").unwrap();
    }
    let failure = oops();
    telar_project::write_build_failure(&root, telar_project::BuildFlavor::Plain, &failure).unwrap();

    let message = wire(&root).err().unwrap().to_string();
    assert!(
        message.contains(
            "src/home.rsx:2: unterminated string literal\\nsrc/list.rsx:2: unterminated string literal\\n2 `.rsx` files could not be transpiled"
        ),
        "{message}"
    );
    assert!(!message.contains("cannot be used"), "{message}");

    let _ = std::fs::remove_dir_all(&root);
}

/// Once the author has edited the file the record names, it may be describing an error that is gone, so the generic advice is true again.
#[test]
fn a_record_for_an_edited_source_is_not_reported() {
    let root = package("edited");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"fixed\"\n").unwrap();
    let failure = oops();
    telar_project::write_build_failure(&root, telar_project::BuildFlavor::Plain, &failure).unwrap();

    let message = wire(&root).err().unwrap().to_string();
    assert!(!message.contains("unterminated"), "{message}");

    let _ = std::fs::remove_dir_all(&root);
}

fn transpiled_under(name: &str, prelude: &[&str]) -> std::path::PathBuf {
    transpiled(name, prelude, false)
}

/// An artifact exactly as `cargo telar transpile` would leave it for one `home.rsx`, recorded under `prelude`, declaring `[preview]` blocks or not.
fn transpiled(name: &str, prelude: &[&str], previews: bool) -> std::path::PathBuf {
    let root = package(name);
    let source = "[view]\ntext \"a\"\n";
    let output = "// generated\n";
    std::fs::write(root.join("src/home.rsx"), source).unwrap();
    let flavor = telar_project::BuildFlavor::Plain;
    let generated = telar_project::generated_dir(&root, flavor);
    std::fs::create_dir_all(&generated).unwrap();
    std::fs::write(generated.join("home.rs"), output).unwrap();
    let index = telar_project::BuildIndex {
        format: telar_project::BUILD_ARTIFACT_FORMAT,
        producer: "test".to_string(),
        telar_version: env!("CARGO_PKG_VERSION").to_string(),
        theme: None,
        prelude: prelude.iter().map(|path| path.to_string()).collect(),
        uses_assets: false,
        entries: vec![telar_project::BuildEntry {
            source: "home.rsx".to_string(),
            hash: telar_project::content_hash(source.as_bytes()),
            output_hash: telar_project::content_hash(output.as_bytes()),
            previews,
            handles: Vec::new(),
        }],
    };
    telar_project::write_build_index(&root, flavor, &index).unwrap();
    root
}

fn entries(declared: &[&str]) -> Vec<telar_project::PreludeEntry> {
    declared
        .iter()
        .map(|entry| telar_project::PreludeEntry::parse(entry).unwrap())
        .collect()
}

#[test]
fn an_artifact_transpiled_under_the_declared_prelude_is_wired() {
    let root = transpiled_under("prelude_agrees", &["telar_components"]);
    let wired = wire_with(&root, &entries(&["telar-components"]));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(wired.map(|files| files.len()).ok(), Some(1));
}

/// Nothing under `src/` changed, so the message has to point at `telar.toml` and at the command that brings the artifact back in line with it.
#[test]
fn an_artifact_transpiled_under_another_prelude_is_refused_naming_both() {
    let one: &[&str] = &["telar_components"];
    let two: &[&str] = &["telar_components", "other"];
    for (label, recorded, declared) in [
        ("added", one, two),
        ("removed", one, &[][..]),
        ("reordered", two, &["other", "telar-components"][..]),
    ] {
        let root = transpiled_under(&format!("prelude_{label}"), recorded);
        let message = wire_with(&root, &entries(declared))
            .err()
            .unwrap_or_else(|| panic!("a prelude {label} since the transpile is refused"))
            .to_string();
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            message.contains("telar.toml declares `prelude"),
            "{message}"
        );
        assert!(
            message.contains("was transpiled with `prelude"),
            "{message}"
        );
        assert!(message.contains("cargo telar transpile"), "{message}");
    }
}

/// Nothing in the package changed: another CLI wrote it, so blaming the sources would send the author looking at files that are right.
#[test]
fn what_another_cli_refused_is_not_laid_on_the_sources() {
    let root = package("foreign_refusal");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"new markup\"\n").unwrap();
    let hash = telar_project::content_hash(&std::fs::read(root.join("src/home.rsx")).unwrap());
    let from_an_older_cli = format!(
        r#"{{"refused": [{{"message": "src/home.rsx:2: oops", "source": {{"path": "home.rsx", "hash": "{hash}"}}}}]}}"#
    );
    std::fs::create_dir_all(root.join(".telar")).unwrap();
    std::fs::write(root.join(".telar/build.failure.json"), from_an_older_cli).unwrap();

    let message = wire(&root).err().unwrap().to_string();
    let _ = std::fs::remove_dir_all(&root);

    assert!(message.contains("an older cargo-telar"), "{message}");
    assert!(message.contains("cargo install"), "{message}");
    assert!(!message.contains("oops"), "{message}");
}

#[test]
fn an_artifact_another_cli_wrote_names_the_format_the_writer_and_the_cli_to_install() {
    let root = transpiled_under("another_cli", &[]);
    let mut index = telar_project::read_build_index(&root, BuildFlavor::Plain).unwrap();
    index.format -= 1;
    index.producer = "cargo-telar 0.2.4 (0123abcde)".to_string();
    telar_project::write_build_index(&root, BuildFlavor::Plain, &index).unwrap();

    let refused = |artifact| wire_as(&root, &[], artifact).err().unwrap().to_string();
    let as_package = refused(ArtifactOwner::Package);
    let by_path = refused(ArtifactOwner::PathLibrary);
    let shipped = refused(ArtifactOwner::ShippedLibrary);
    let _ = std::fs::remove_dir_all(&root);

    for message in [&as_package, &by_path, &shipped] {
        assert!(
            message.contains(&format!("format {}", index.format))
                && message.contains(&format!("format {}", telar_project::BUILD_ARTIFACT_FORMAT)),
            "{message}"
        );
        assert!(
            message.contains("cargo-telar 0.2.4 (0123abcde)"),
            "{message}"
        );
        assert!(!message.contains("sources"), "{message}");
    }
    for message in [&as_package, &by_path] {
        assert!(
            message.contains("cargo install --path") && message.contains("cargo telar transpile"),
            "{message}"
        );
    }
    assert!(!shipped.contains("cargo install"), "{shipped}");
}

#[test]
fn a_source_edited_since_is_named_and_the_prelude_that_agrees_is_not() {
    let root = transpiled_under("prelude_same_edited", &["telar_components"]);
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"b\"\n").unwrap();
    let message = wire_with(&root, &entries(&["telar_components"]))
        .err()
        .unwrap()
        .to_string();
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        message.contains("`src/home.rsx` was edited since"),
        "{message}"
    );
    assert!(message.contains("cargo telar transpile"), "{message}");
    assert!(!message.contains("prelude"), "{message}");
}

use super::ArtifactOwner;
use telar_project::BuildFlavor;

#[test]
fn a_library_compiled_for_another_package_is_plain_whatever_was_asked() {
    for requested in BuildFlavor::ALL {
        for (shipped, artifact) in [
            (false, ArtifactOwner::PathLibrary),
            (true, ArtifactOwner::ShippedLibrary),
        ] {
            let wiring = super::Wiring::decide(true, false, shipped, requested);
            assert_eq!(wiring.flavor, BuildFlavor::Plain, "{requested:?}");
            assert_eq!(wiring.artifact, artifact);
        }
    }
}

/// Selected on the command line, a library is being developed — its signals hot — so it gets what the build asked for, like an application.
#[test]
fn a_selected_library_and_any_application_get_the_flavor_asked_for() {
    for requested in BuildFlavor::ALL {
        for (library, primary) in [(true, true), (false, true), (false, false)] {
            let wiring = super::Wiring::decide(library, primary, false, requested);
            assert_eq!(
                wiring.flavor, requested,
                "library {library}, primary {primary}"
            );
            assert_eq!(wiring.artifact, ArtifactOwner::Package);
        }
    }
}

/// A shipped library's artifact ships with it, so a version mismatch is fixed by the dependency's version, never by a command the consumer cannot run on a registry copy.
#[test]
fn a_library_artifact_for_another_telar_names_both_versions() {
    let root = transpiled_under("library_version", &[]);
    let mut index = telar_project::read_build_index(&root, BuildFlavor::Plain).unwrap();
    index.telar_version = "0.0.1-other".to_string();
    telar_project::write_build_index(&root, BuildFlavor::Plain, &index).unwrap();

    let refused = |artifact| wire_as(&root, &[], artifact).err().unwrap().to_string();
    let as_dependency = refused(ArtifactOwner::ShippedLibrary);
    let by_path = refused(ArtifactOwner::PathLibrary);
    let as_package = refused(ArtifactOwner::Package);
    let _ = std::fs::remove_dir_all(&root);

    assert!(
        as_dependency.contains("`kit`") && as_dependency.contains("for telar 0.0.1-other"),
        "{as_dependency}"
    );
    assert!(
        as_dependency.contains(super::ARTIFACT_TELAR_VERSION),
        "{as_dependency}"
    );
    assert!(
        !as_dependency.contains("cargo telar transpile"),
        "{as_dependency}"
    );
    assert!(
        by_path.contains("`kit`")
            && by_path.contains("for telar 0.0.1-other")
            && by_path.contains("cargo telar transpile"),
        "{by_path}"
    );
    assert!(as_package.contains("for telar 0.0.1-other"), "{as_package}");
    assert!(as_package.contains("cargo telar transpile"), "{as_package}");
}

/// What the handshake compares against is this macro's own version, which is the consumer's: an artifact recorded for it is wired with no `cargo metadata` asked from the package's directory.
#[test]
fn a_library_artifact_for_this_telar_is_wired() {
    let root = transpiled_under("library_current", &[]);
    let wired = wire_as(&root, &[], ArtifactOwner::ShippedLibrary);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(wired.map(|files| files.len()).ok(), Some(1));
}

#[test]
fn a_library_without_an_artifact_is_told_who_produces_it() {
    let root = package("library_absent");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    let refused = |artifact| wire_as(&root, &[], artifact).err().unwrap().to_string();
    let shipped = refused(ArtifactOwner::ShippedLibrary);
    let by_path = refused(ArtifactOwner::PathLibrary);
    let _ = std::fs::remove_dir_all(&root);

    assert!(shipped.contains("`kit` is a telar library"), "{shipped}");
    assert!(shipped.contains("Whoever packages `kit`"), "{shipped}");
    assert!(!shipped.contains("cargo install"), "{shipped}");

    assert!(by_path.contains("`kit` is a telar library"), "{by_path}");
    assert!(
        by_path.contains("dependency by path: run `cargo telar transpile`"),
        "{by_path}"
    );
    assert!(!by_path.contains("Whoever packages"), "{by_path}");
}

/// A library is transpiled against no theme type, so an invocation naming one is told why rather than compared against an artifact that records none.
#[test]
fn a_library_naming_a_theme_type_is_refused() {
    let root = package("library_named_theme");
    std::fs::write(root.join("telar.toml"), "[telar]\nlibrary = true\n").unwrap();
    let telar = telar_project::TelarManifest::load(&root).unwrap().telar;
    let named = super::check_theme_agrees(&telar, Some("crate::KitTheme"));
    let unnamed = super::check_theme_agrees(&telar, None);
    let _ = std::fs::remove_dir_all(&root);

    let message = named.err().unwrap().to_string();
    assert!(message.contains("`[telar] library`"), "{message}");
    assert!(message.contains("crate::KitTheme"), "{message}");
    assert!(message.contains("ThemeTokens"), "{message}");
    assert!(unnamed.is_ok());
}

/// The key an application declares is still compared, and a library has none for the comparison to find.
#[test]
fn only_an_application_has_a_declared_theme_to_agree_with() {
    let app = package("app_declared_theme");
    std::fs::write(
        app.join("telar.toml"),
        "[telar]\ntheme = \"crate::AppTheme\"\n",
    )
    .unwrap();
    let app_telar = telar_project::TelarManifest::load(&app).unwrap().telar;
    let agrees = super::check_theme_agrees(&app_telar, Some("crate::AppTheme"));
    let disagrees = super::check_theme_agrees(&app_telar, Some("crate::Other"));
    let library = package("library_declared_theme");
    std::fs::write(library.join("telar.toml"), "[telar]\nlibrary = true\n").unwrap();
    let library_theme = telar_project::theme_type_in_config(
        &telar_project::TelarManifest::load(&library).unwrap().telar,
    );
    let _ = std::fs::remove_dir_all(&app);
    let _ = std::fs::remove_dir_all(&library);

    assert!(agrees.is_ok());
    assert!(disagrees.is_err());
    assert_eq!(library_theme, None);
}

fn files_under(dir: &std::path::Path) -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_under(&path));
        }
        found.push((
            path.clone(),
            std::fs::metadata(&path).unwrap().modified().unwrap(),
        ));
    }
    found.sort();
    found
}

fn set_read_only(dir: &std::path::Path, read_only: bool) {
    for (path, _) in files_under(dir)
        .into_iter()
        .chain([(dir.to_path_buf(), std::time::SystemTime::UNIX_EPOCH)])
    {
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(read_only);
        std::fs::set_permissions(&path, permissions).unwrap();
    }
}

/// A library unpacked from a registry: transpiled and given its module tree elsewhere, then wired from a directory nothing may write to, in a build whose features asked for hot reload and previews.
#[test]
fn a_library_dependency_is_wired_from_a_read_only_package_without_writing() {
    let root = transpiled_under("library_read_only", &[]);
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    std::fs::write(
        root.join(telar_project::MANIFEST_FILENAME),
        "[telar]\nlibrary = true\n",
    )
    .unwrap();
    telar_project::ModuleTree::discover(
        &root.join("src"),
        &telar_project::generated_dir(&root, BuildFlavor::Plain),
        BuildFlavor::Plain.site_file_name(),
        telar_project::TelarManifest::load(&root)
            .unwrap()
            .telar
            .module_visibility(),
    )
    .write()
    .unwrap();
    let before = files_under(&root);
    set_read_only(&root, true);

    let as_dependency = super::wire_package(
        root.clone(),
        "kit".into(),
        false,
        BuildFlavor::Hot,
        super::Invocation::Modules,
        None,
    );
    let selected = super::wire_package(
        root.clone(),
        "kit".into(),
        true,
        BuildFlavor::Hot,
        super::Invocation::Modules,
        None,
    );

    let after = files_under(&root);
    set_read_only(&root, false);
    let _ = std::fs::remove_dir_all(&root);

    let output = as_dependency.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(output.flavor, BuildFlavor::Plain);
    assert!(
        output
            .include_stmts
            .to_string()
            .contains("\".telar/modules.rs\""),
        "{}",
        output.include_stmts
    );
    assert_eq!(before, after, "nothing under the package was written");
    let refused = selected
        .err()
        .expect("selected, it asks for the hot artifact it was never given")
        .to_string();
    assert!(refused.contains("no transpiled `.rsx`"), "{refused}");
}

/// The macro no longer writes the module tree, so a Rust module added since the CLI ran is reported, not silently left undeclared.
#[test]
fn a_module_tree_older_than_the_sources_is_refused() {
    let root = transpiled_under("stale_tree", &[]);
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    let generated = telar_project::generated_dir(&root, BuildFlavor::Plain);
    let discover = || {
        telar_project::ModuleTree::discover(
            &root.join("src"),
            &generated,
            BuildFlavor::Plain.site_file_name(),
            telar_project::TelarManifest::load(&root)
                .unwrap()
                .telar
                .module_visibility(),
        )
    };
    let package = super::Package {
        dir: root.clone(),
        name: "kit".into(),
        wiring: super::Wiring::decide(false, true, false, BuildFlavor::Plain),
    };
    let missing = super::check_module_tree(&package, &discover())
        .err()
        .unwrap()
        .to_string();
    discover().write().unwrap();
    let current = super::check_module_tree(&package, &discover());
    std::fs::write(root.join("src/extra.rs"), "").unwrap();
    let stale = super::check_module_tree(&package, &discover())
        .err()
        .unwrap()
        .to_string();
    let _ = std::fs::remove_dir_all(&root);

    assert!(missing.contains("has no module tree"), "{missing}");
    assert!(current.is_ok());
    assert!(stale.contains("no longer matches `src/`"), "{stale}");
    assert!(stale.contains("cargo telar transpile"), "{stale}");
}

/// A package with no `.rsx` whose catalog the CLI baked with `keys`, wired for `flavor`: what `rsx_modules!` sees in a crate that only translates.
fn with_baked_catalog(
    name: &str,
    telar_toml: &str,
    flavor: telar_project::BuildFlavor,
    keys: &[&str],
) -> std::path::PathBuf {
    let root = package(name);
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    std::fs::write(root.join(telar_project::MANIFEST_FILENAME), telar_toml).unwrap();
    let telar_dir = root.join(".telar");
    std::fs::create_dir_all(&telar_dir).unwrap();
    let index = telar_project::CatalogIndex {
        format: telar_project::CATALOG_ARTIFACT_FORMAT,
        producer: "test".to_string(),
        telar_version: env!("CARGO_PKG_VERSION").to_string(),
        entries: keys
            .iter()
            .map(|key| telar_project::CatalogEntry {
                key: key.to_string(),
                args: Vec::new(),
            })
            .collect(),
        sources: Vec::new(),
    };
    std::fs::write(
        telar_dir.join(telar_project::CATALOG_INDEX_FILENAME),
        index.to_json(),
    )
    .unwrap();
    std::fs::write(
        telar_dir.join(telar_project::CATALOG_SOURCE_FILENAME),
        "// generated\n",
    )
    .unwrap();
    telar_project::ModuleTree::discover(
        &root.join("src"),
        &telar_project::generated_dir(&root, flavor),
        flavor.site_file_name(),
        telar_project::TelarManifest::load(&root)
            .unwrap()
            .telar
            .module_visibility(),
    )
    .write()
    .unwrap();
    root
}

/// The function the expansion's load-time constructor installs its catalog with, or `None` when it emits no constructor.
fn catalog_installer(
    root: &std::path::Path,
    flavor: telar_project::BuildFlavor,
    invocation: super::Invocation,
) -> Option<&'static str> {
    let output = super::wire_package(
        root.to_path_buf(),
        "kit".into(),
        true,
        flavor,
        invocation,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let wired = output.include_stmts.to_string();
    ["set_catalog_if_unset", "set_catalog"]
        .into_iter()
        .find(|installer| wired.contains(&format!("{installer} (& self :: __rsx_i18n :: CATALOG)")))
}

/// The hot flavors are the dylib a reload swaps in: it carries its own constructor, so every load installs the catalog it holds into its own copy of the runtime.
#[test]
fn an_application_catalog_is_installed_as_its_binary_loads_in_every_flavor() {
    use telar_project::BuildFlavor;
    for flavor in BuildFlavor::ALL {
        let root = with_baked_catalog(
            &format!("installs_{flavor:?}"),
            "[telar]\n",
            flavor,
            &["greeting"],
        );
        let app = catalog_installer(&root, flavor, super::Invocation::App);
        let modules = catalog_installer(&root, flavor, super::Invocation::Modules);
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(app, Some("set_catalog"), "{flavor:?}");
        assert_eq!(modules, Some("set_catalog_if_unset"), "{flavor:?}");
    }
}

/// A library's strings are what the application overrides, so its catalog must never take the application's place.
#[test]
fn a_library_catalog_is_never_installed() {
    let flavor = telar_project::BuildFlavor::Plain;
    let root = with_baked_catalog(
        "library_catalog",
        "[telar]\nlibrary = true\n",
        flavor,
        &["greeting"],
    );
    let installer = catalog_installer(&root, flavor, super::Invocation::Modules);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(installer, None);
}

/// The CLI bakes an empty catalog for an application with no `locales/`, and there is nothing in it to install.
#[test]
fn an_empty_catalog_is_not_installed() {
    let flavor = telar_project::BuildFlavor::Plain;
    let root = with_baked_catalog("empty_catalog", "[telar]\n", flavor, &[]);
    let installer = catalog_installer(&root, flavor, super::Invocation::App);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(installer, None);
}

const ICON_NOTICE: &str = "Icons in kit\n\nmdi — Material Design Icons\n";

/// The text the expansion compiles into the binary, or `None` when it emits no installer.
fn icon_notice_installer(
    root: &std::path::Path,
    flavor: telar_project::BuildFlavor,
    invocation: super::Invocation,
) -> Option<String> {
    let output = super::wire_package(
        root.to_path_buf(),
        "kit".into(),
        true,
        flavor,
        invocation,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let wired = output.include_stmts.to_string();
    let rerun = output.rerun_stmts.to_string();
    let notice = telar_project::icon_notice_file(root)?;
    let path = notice.to_string_lossy().to_string();
    let installed = wired.contains(&format!(
        ":: telar :: __install_icon_licenses (include_str ! ({path:?}))"
    ));
    assert_eq!(
        installed,
        rerun.contains(&format!("include_str ! ({path:?})"))
    );
    installed.then(|| std::fs::read_to_string(notice).unwrap())
}

fn write_icon_notice(root: &std::path::Path) {
    std::fs::write(
        root.join(".telar")
            .join(telar_project::ICONS_NOTICE_FILENAME),
        ICON_NOTICE,
    )
    .unwrap();
}

/// Every flavor, the hot ones included: the dylib a reload swaps in carries its own constructor and installs the notice into its own copy of the facade.
#[test]
fn an_application_compiles_its_icon_notice_in_and_installs_it_as_its_binary_loads() {
    use telar_project::BuildFlavor;
    for flavor in BuildFlavor::ALL {
        let root = with_baked_catalog(&format!("icon_notice_{flavor:?}"), "[telar]\n", flavor, &[]);
        write_icon_notice(&root);
        let app = icon_notice_installer(&root, flavor, super::Invocation::App);
        let modules = icon_notice_installer(&root, flavor, super::Invocation::Modules);
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(app.as_deref(), Some(ICON_NOTICE), "{flavor:?}");
        assert_eq!(modules.as_deref(), Some(ICON_NOTICE), "{flavor:?}");
    }
}

/// A bake that found no icons removes the notice, and an application without one installs nothing, so `licenses()` answers `None`.
#[test]
fn an_application_that_baked_no_icons_installs_no_notice() {
    let flavor = telar_project::BuildFlavor::Plain;
    let root = with_baked_catalog("no_icon_notice", "[telar]\n", flavor, &[]);
    let wired = super::wire_package(
        root.clone(),
        "kit".into(),
        true,
        flavor,
        super::Invocation::App,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"))
    .include_stmts
    .to_string();
    let _ = std::fs::remove_dir_all(&root);

    assert!(!wired.contains("__install_icon_licenses"), "{wired}");
}

/// The application's notice lists the library's icons already, and a library installing its own would replace it.
#[test]
fn a_library_never_installs_an_icon_notice() {
    let flavor = telar_project::BuildFlavor::Plain;
    let root = with_baked_catalog(
        "library_icon_notice",
        "[telar]\nlibrary = true\n",
        flavor,
        &[],
    );
    write_icon_notice(&root);
    let installer = icon_notice_installer(&root, flavor, super::Invocation::Modules);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(installer, None);
}

fn spaced(tokens: proc_macro2::TokenStream) -> String {
    tokens.to_string()
}

/// A crate with Rust previews defines its own `telar_all_previews` beside the macro call, which only an item reached through a glob lets it shadow.
#[test]
fn the_rsx_table_is_a_default_a_crate_can_shadow() {
    let consts = [quote::quote! { crate::card::CARD_PREVIEW_ENTRIES }];
    let table = spaced(super::previews_table(&consts));
    assert!(table.starts_with(":: telar :: __previews !"), "{table}");
    assert!(table.contains("pub use __telar_previews :: * ;"), "{table}");
    assert!(
        table.contains("pub (crate) fn telar_rsx_previews ()"),
        "{table}"
    );
    assert!(
        table.contains("crate :: card :: CARD_PREVIEW_ENTRIES"),
        "{table}"
    );
    assert!(table.contains("pub fn telar_all_previews ()"), "{table}");
}

/// A library compiled as a dependency is wired from its Plain artifact whatever the build asked for, and that artifact carries its previews behind the gate, so its table names them for the application that lists it.
#[test]
fn a_library_dependency_lists_its_rsx_previews() {
    let root = transpiled("dependency_previews", &[], true);
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    std::fs::write(
        root.join(telar_project::MANIFEST_FILENAME),
        "[telar]\nlibrary = true\n",
    )
    .unwrap();
    telar_project::ModuleTree::discover(
        &root.join("src"),
        &telar_project::generated_dir(&root, BuildFlavor::Plain),
        BuildFlavor::Plain.site_file_name(),
        telar_project::TelarManifest::load(&root)
            .unwrap()
            .telar
            .module_visibility(),
    )
    .write()
    .unwrap();

    let output = super::wire_package(
        root.clone(),
        "kit".into(),
        false,
        BuildFlavor::Hot,
        super::Invocation::Modules,
        None,
    );
    let _ = std::fs::remove_dir_all(&root);

    let output = output.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(output.flavor, BuildFlavor::Plain);
    let table = spaced(super::previews_table(&output.preview_const_idents));
    assert!(
        table.contains("crate :: home :: HOME_PREVIEW_ENTRIES"),
        "{table}"
    );
}

fn library_previews(
    name: &str,
    telar_toml: &str,
    primary: bool,
) -> Result<proc_macro2::TokenStream, proc_macro2::TokenStream> {
    let root = package(name);
    std::fs::write(root.join(telar_project::MANIFEST_FILENAME), telar_toml).unwrap();
    let manifest = telar_project::TelarManifest::load(&root).unwrap();
    let expansion = super::library_previews_expansion(&root, &manifest, primary);
    let _ = std::fs::remove_dir_all(&root);
    expansion
}

/// The list the test runs is the one an application including the library shows, wherever in the crate the macro is written.
#[test]
fn a_library_tests_every_preview_its_crate_root_lists_from_one_unit_test() {
    let test = spaced(
        library_previews("library_previews", "[telar]\nlibrary = true\n", true)
            .unwrap_or_else(|e| panic!("{e}")),
    );
    assert!(test.starts_with(":: telar :: __previews !"), "{test}");
    assert!(
        test.contains("# [cfg (test)] # [test] fn __telar_library_previews ()"),
        "{test}"
    );
    assert!(
        test.contains(":: telar :: preview :: test_run :: __test_library (crate :: telar_all_previews () , :: telar :: AppConfig :: default () . with_fonts ("),
        "{test}"
    );
}

#[test]
fn a_library_compiled_for_another_package_carries_no_previews_test() {
    let expansion = library_previews(
        "library_previews_dependency",
        "[telar]\nlibrary = true\n",
        false,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(expansion.is_empty(), "{expansion}");
}

/// An application's binary tests its previews, so a library's test written in one would be a second run nothing starts.
#[test]
fn an_application_writing_library_previews_is_refused_naming_the_macro() {
    let error = library_previews("application_previews", "[telar]\n", true)
        .expect_err("an application is refused")
        .to_string();
    assert!(error.contains("compile_error"), "{error}");
    assert!(error.contains("`library_previews!`"), "{error}");
}

#[test]
fn an_application_sets_itself_up_and_lists_its_previews_then_each_included_crates() {
    let includes = ["telar_components", "my_plugin"]
        .map(|name| proc_macro2::Ident::new(name, proc_macro2::Span::call_site()));
    let collected = spaced(super::app_previews_fn(
        &syn::parse_quote!({
            prepare();
        }),
        &includes,
    ));
    assert!(
        collected.contains("{ prepare () ; } :: telar :: preview :: host :: speak_the_app_language () ; [telar_all_previews () , :: telar_components :: telar_all_previews () , :: my_plugin :: telar_all_previews ()] . concat ()"),
        "{collected}"
    );
}

/// A build without previews still names each included crate, so the dependency the previews need is used in every build.
#[test]
fn an_included_crate_is_named_outside_the_previews_gate() {
    let includes = ["telar_components", "my_plugin"]
        .map(|name| proc_macro2::Ident::new(name, proc_macro2::Span::call_site()));
    let collected = spaced(super::app_previews_fn(
        &syn::parse_quote!({
            prepare();
        }),
        &includes,
    ));
    let gate = collected
        .find(":: telar :: __previews !")
        .unwrap_or_else(|| panic!("{collected}"));
    for named in ["use :: telar_components as _ ;", "use :: my_plugin as _ ;"] {
        let at = collected
            .find(named)
            .unwrap_or_else(|| panic!("{named}: {collected}"));
        assert!(at < gate, "{named} before the gate: {collected}");
    }
}

/// The workshop is named only under its own feature, and only for a package that declares it, so a package without it never sees a feature cfg it does not define.
#[test]
fn the_preview_shell_is_the_workshop_only_under_its_feature() {
    let krate = proc_macro2::Ident::new("telar_workshop", proc_macro2::Span::call_site());
    let shell = spaced(super::preview_shell("app", Some(&krate)));
    assert!(
        shell.contains(":: telar :: __previews ! { :: telar :: __preview_host ! {"),
        "{shell}"
    );
    assert!(
        shell.contains("# [cfg (feature = \"telar-workshop\")] let shell = :: telar_workshop :: WorkshopApp :: new (entries) . project_name (:: core :: env ! (\"CARGO_PKG_NAME\")) ;"),
        "{shell}"
    );
    assert!(
        shell.contains("# [cfg (not (feature = \"telar-workshop\"))] let shell = :: core :: compile_error ! (\"this build has telar's preview host without `app`'s `telar-workshop` feature"),
        "{shell}"
    );
}

/// With no workshop to open them in, a build with the preview host does not compile, and says what adds it.
#[test]
fn a_package_without_the_workshop_cannot_build_the_preview_host() {
    let shell = spaced(super::preview_shell("app", None));
    assert!(
        shell.contains(":: core :: compile_error ! (\"`cargo telar preview` shows the previews in `telar-workshop`, which `app` does not declare: add it with `cargo add -p app telar-workshop --optional`\")"),
        "{shell}"
    );
    assert!(!shell.contains("cfg (feature"), "{shell}");
    assert!(!shell.contains("WorkshopApp"), "{shell}");
}

#[test]
fn an_application_is_compiled_with_the_id_it_is_packaged_under() {
    let identity = |app_id: Option<&str>| {
        let mut manifest = telar_project::TelarManifest::default();
        manifest.telar.app_id = app_id.map(|id| telar_project::AppId::parse(id).unwrap());
        let packaged = manifest.telar.known_as("telar-macros");
        let expansion = super::identity_expansion(std::path::Path::new("/"), &manifest).unwrap();
        (spaced(expansion), packaged)
    };
    for app_id in [Some("org.example.Notes"), None] {
        let (expansion, packaged) = identity(app_id);
        assert!(expansion.contains("\"telar-macros\""), "{expansion}");
        assert!(
            expansion.contains(&format!("\"{packaged}\"")),
            "{expansion}"
        );
    }
}

#[test]
fn an_edit_of_the_file_that_declares_the_id_compiles_the_application_again() {
    let root = package("identity_rerun");
    let telar_toml = root.join(telar_project::MANIFEST_FILENAME);
    std::fs::write(&telar_toml, "[telar]\napp_id = \"org.example.Notes\"\n").unwrap();
    let manifest = telar_project::TelarManifest::load(&root).unwrap();
    let expansion = spaced(super::identity_expansion(&root, &manifest).unwrap());
    let _ = std::fs::remove_dir_all(&root);
    let tracked = format!("include_str ! ({:?})", telar_toml.display().to_string());
    assert!(expansion.contains(&tracked), "{expansion}");
}

#[test]
fn a_library_has_no_identity_of_its_own() {
    let mut manifest = telar_project::TelarManifest::default();
    manifest.telar.library = true;
    let error = super::identity_expansion(std::path::Path::new("/"), &manifest).unwrap_err();
    assert!(spaced(error).contains("compile_error !"));
}
