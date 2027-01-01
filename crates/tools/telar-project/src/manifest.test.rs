use platform_core::{FullscreenMode, WindowPosition};

use super::*;

fn package(name: &str, manifest: Option<&str>) -> PathBuf {
    let root = std::env::temp_dir().join(format!("telar_manifest_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    if let Some(content) = manifest {
        std::fs::write(root.join(MANIFEST_FILENAME), content).unwrap();
    }
    root
}

#[test]
fn a_package_with_no_manifest_gets_the_defaults() {
    let root = package("absent", None);
    let manifest = TelarManifest::load(&root).expect("no file is not an error");
    assert_eq!(manifest, TelarManifest::default());
    assert_eq!(manifest.telar.assets_root(&root), root.join("assets"));
}

#[test]
fn every_key_the_schema_names_round_trips() {
    let root = package(
        "full",
        Some(
            r#"
[telar]
app_id = "org.example.Notes"
backend = "software"
assets = "art"
theme = "app::Theme"

[telar.dev]
devtools = false

[telar.dev.window]
title = "dev"
width = 1024

[telar.i18n]
root_dir = "strings"
scan_dir = "lang"
default_locale = "es"
"#,
        ),
    );
    let telar = TelarManifest::load(&root)
        .expect("a full manifest parses")
        .telar;
    assert_eq!(telar.known_as("notes").as_str(), "org.example.Notes");
    assert_eq!(telar.backend, Some(RendererChoice::Software));
    assert_eq!(telar.assets_root(&root), root.join("art"));
    assert_eq!(telar.theme.as_deref(), Some("app::Theme"));
    assert_eq!(telar.dev.devtools, Some(false));
    assert_eq!(telar.dev.window.as_ref().unwrap().width, Some(1024));
    assert_eq!(telar.locales_root(&root), Some(root.join("strings")));
    assert_eq!(telar.catalog_scan_dir().as_deref(), Some("lang"));
    assert_eq!(
        telar.default_locale(),
        Some(semantics_core::locale_tag!("es"))
    );
}

/// The whole reason this file exists. Every reader treated an unrecognized key as absent, so a setting that was off and a setting that was misspelled looked identical — and `cargo-telar`'s own comment records the release where that shipped.
#[test]
fn a_misspelled_key_is_an_error_that_names_it() {
    for (label, manifest) in [
        ("top level", "[telar]\nbackends = \"software\"\n"),
        ("dev", "[telar.dev]\ndevtool = true\n"),
        ("window", "[telar.dev.window]\nwith = 800\n"),
        ("i18n", "[telar.i18n]\nscann = \"lang\"\n"),
        ("web", "[telar.web]\ntemplat = \"page.html\"\n"),
        ("table", "[telarr]\nbackend = \"software\"\n"),
    ] {
        let root = package(&format!("typo_{}", label.replace(' ', "_")), Some(manifest));
        let error = TelarManifest::load(&root)
            .expect_err(&format!("a typo in the {label} table has to be an error"));
        let text = error.to_string();
        let key = manifest
            .lines()
            .find(|line| line.contains('='))
            .and_then(|line| line.split('=').next())
            .map(str::trim)
            .unwrap_or_default();
        let named = text.contains(key) || text.contains("telarr");
        assert!(
            named,
            "the {label} error should name the key it refused: {text}"
        );
    }
}

#[test]
fn a_key_s_former_name_is_refused_with_the_one_to_write() {
    for (table, former, value, now) in [
        ("i18n", "root", "\"strings\"", "root_dir"),
        ("i18n", "scan", "false", "scan_dir"),
        ("i18n", "default", "\"es\"", "default_locale"),
        (
            "web",
            "description",
            "\"site.description\"",
            "description_key",
        ),
    ] {
        let root = package(
            &format!("former_{table}_{former}"),
            Some(&format!("[telar.{table}]\n{former} = {value}\n")),
        );
        let error = TelarManifest::load(&root).expect_err("the former name is refused");
        let expected = format!("`[telar.{table}] {former}` is spelled `{now}`");
        assert!(error.to_string().contains(&expected), "{error}");
    }
}

/// A value of the right shape but the wrong word is caught too, so `backend = "gpu"` is not silently `auto` and `fullscreen = "Borderless"` is not silently windowed.
#[test]
fn an_unknown_value_is_refused_naming_its_key_and_the_values_it_takes() {
    for (label, manifest, key, expected) in [
        (
            "backend",
            "[telar]\nbackend = \"gpu\"\n",
            "backend",
            "`auto`, `hardware` or `software`",
        ),
        (
            "fullscreen",
            "[telar.dev.window]\nfullscreen = \"Borderless\"\n",
            "fullscreen",
            "`disabled`, `borderless` or `exclusive`",
        ),
        (
            "position",
            "[telar.dev.window]\nposition = \"10 20\"\n",
            "position",
            "`centered` or `<x>,<y>`",
        ),
    ] {
        let root = package(&format!("unknown_{label}"), Some(manifest));
        let text = TelarManifest::load(&root)
            .expect_err(&format!("an unknown {label} has to be an error"))
            .to_string();
        assert!(text.contains(key), "names `{key}`: {text}");
        assert!(text.contains(expected), "names {expected}: {text}");
    }
}

#[test]
fn the_dev_window_reads_its_fullscreen_mode_and_position() {
    let root = package(
        "window_values",
        Some("[telar.dev.window]\nfullscreen = \"exclusive\"\nposition = \"10, -20\"\n"),
    );
    let window = TelarManifest::load(&root)
        .expect("both values parse")
        .telar
        .dev
        .window
        .expect("the window table is there");
    assert_eq!(window.fullscreen, Some(FullscreenMode::Exclusive));
    assert_eq!(window.position, Some(WindowPosition::At(10, -20)));
}

#[test]
fn the_pre_i18n_table_keys_are_refused() {
    for key in ["locales = \"strings\"", "default_locale = \"fr\""] {
        let root = package("legacy", Some(&format!("[telar]\n{key}\n")));
        let error = TelarManifest::load(&root).expect_err("a removed key has to be an error");
        assert!(error.to_string().contains("unknown field"), "{error}");
    }
}

#[test]
fn a_discovery_source_is_turned_off_with_false_and_never_with_an_empty_name() {
    let root = package(
        "disabled",
        Some("[telar.i18n]\nroot_dir = false\nscan_dir = false\n"),
    );
    let telar = TelarManifest::load(&root).unwrap().telar;
    assert_eq!(telar.locales_root(&root), None);
    assert_eq!(telar.catalog_scan_dir(), None);

    let root = package("empty", Some("[telar.i18n]\nroot_dir = \"\"\n"));
    assert!(TelarManifest::load(&root).is_err());
}

#[test]
fn an_absent_or_true_source_uses_its_default_directory() {
    let root = package("defaults", Some("[telar.i18n]\nscan_dir = true\n"));
    let telar = TelarManifest::load(&root).unwrap().telar;
    assert_eq!(telar.locales_root(&root), Some(root.join("locales")));
    assert_eq!(telar.catalog_scan_dir().as_deref(), Some("i18n"));
}

/// A workspace declares once what its packages share. Every package answering the same way is the common case, and saying it in eight files is how the eight drift apart.
#[test]
fn a_package_inherits_the_workspace_manifest_key_by_key() {
    let root = std::env::temp_dir().join(format!("telar_inherit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let package_root = root.join("crates/ui");
    std::fs::create_dir_all(&package_root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar]\nbackend = \"software\"\ntheme = \"config::Nord\"\n",
    )
    .unwrap();
    std::fs::write(
        package_root.join(MANIFEST_FILENAME),
        "[telar]\ntheme = \"ui::Own\"\n",
    )
    .unwrap();

    let telar = TelarManifest::load(&package_root)
        .expect("both manifests parse")
        .telar;
    assert_eq!(telar.backend, Some(RendererChoice::Software), "inherited");
    assert_eq!(telar.theme.as_deref(), Some("ui::Own"), "overridden");

    std::fs::remove_file(package_root.join(MANIFEST_FILENAME)).unwrap();
    let telar = TelarManifest::load(&package_root)
        .expect("a package with no manifest of its own")
        .telar;
    assert_eq!(telar.theme.as_deref(), Some("config::Nord"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_package_dev_window_overrides_the_workspace_window_key_by_key() {
    let root = std::env::temp_dir().join(format!("telar_inherit_window_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let package_root = root.join("crates/ui");
    std::fs::create_dir_all(&package_root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar.dev]\ndevtools = true\n\n[telar.dev.window]\ntitle = \"shared\"\nwidth = 800\nheight = 600\nfullscreen = \"exclusive\"\n",
    )
    .unwrap();
    std::fs::write(
        package_root.join(MANIFEST_FILENAME),
        "[telar.dev.window]\nwidth = 1024\nposition = \"10, 20\"\n",
    )
    .unwrap();

    let dev = TelarManifest::load(&package_root)
        .expect("both manifests parse")
        .telar
        .dev;
    assert_eq!(dev.devtools, Some(true));
    assert_eq!(
        dev.window,
        Some(WindowSection {
            title: Some("shared".to_string()),
            width: Some(1024),
            height: Some(600),
            fullscreen: Some(FullscreenMode::Exclusive),
            position: Some(WindowPosition::At(10, 20)),
            ..WindowSection::default()
        })
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_project_without_a_web_table_gets_the_web_defaults() {
    let root = package("web_defaults", Some("[telar]\nbackend = \"auto\"\n"));
    let web = TelarManifest::load(&root).unwrap().telar.web;
    assert_eq!(
        web.template_path(&root),
        (root.join("web/index.html"), false)
    );
    assert_eq!(web.public_dir(&root), (root.join("web/public"), false));
}

#[test]
fn the_web_table_names_its_template_and_public_directory() {
    let root = package(
        "web_named",
        Some("[telar.web]\ntemplate = \"site/page.html\"\npublic = \"static\"\n"),
    );
    let web = TelarManifest::load(&root).unwrap().telar.web;
    assert_eq!(
        web.template_path(&root),
        (root.join("site/page.html"), true)
    );
    assert_eq!(web.public_dir(&root), (root.join("static"), true));
}

#[test]
fn the_site_keys_are_inherited_key_by_key() {
    let root = std::env::temp_dir().join(format!("telar_inherit_web_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let package_root = root.join("apps/site");
    std::fs::create_dir_all(&package_root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar.web]\norigin = \"https://example.com\"\nhost = \"cloudflare-pages\"\ndescription_key = \"site.description\"\n",
    )
    .unwrap();
    std::fs::write(
        package_root.join(MANIFEST_FILENAME),
        "[telar.web]\nog_image = \"og.png\"\ntheme_color = \"#000\"\ndescription_key = \"app.description\"\n",
    )
    .unwrap();

    let web = TelarManifest::load(&package_root)
        .expect("an image of the site is fine once the workspace names the origin")
        .telar
        .web;
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(web.origin(), Some("https://example.com"));
    assert_eq!(web.host(), crate::WebHost::CloudflarePages);
    assert_eq!(web.description_key.as_deref(), Some("app.description"));
    assert_eq!(
        web.og_image,
        Some(crate::OgImage::Shared("og.png".to_string()))
    );
    assert_eq!(web.base_path(), "/");
}

#[test]
fn a_web_table_that_cannot_describe_a_site_is_an_error_naming_the_key() {
    let root = package(
        "web_invalid",
        Some("[telar.web]\norigin = \"example.com\"\n"),
    );
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    assert!(error.contains("origin"), "{error}");
}

#[test]
fn a_package_naming_any_face_replaces_the_workspace_set_whole() {
    let root = std::env::temp_dir().join(format!("telar_inherit_fonts_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let package_root = root.join("crates/ui");
    std::fs::create_dir_all(&package_root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    let face = |family: &str| format!("[[telar.fonts]]\nfamily = \"{family}\"\nsrc = \"f.ttf\"\n");
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        format!("{}{}", face("Shared"), face("Mono")),
    )
    .unwrap();
    std::fs::write(package_root.join(MANIFEST_FILENAME), "[telar]\n").unwrap();
    let inherited = TelarManifest::load(&package_root).unwrap().telar.fonts;
    assert_eq!(inherited.len(), 2);

    std::fs::write(package_root.join(MANIFEST_FILENAME), face("Own")).unwrap();
    let own = TelarManifest::load(&package_root).unwrap().telar.fonts;
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].family, "Own");
}

#[test]
fn a_prerender_table_names_the_readers_pages_are_written_for() {
    let root = package(
        "web_prerender",
        Some(
            "[telar.web.prerender]\nwidths = [390, 1280]\ncolor_schemes = [\"dark\"]\nlocales = [\"es-CL\"]\nregional = \"fw-mon-hc-h23\"\ndead_links = \"deny\"\nwait = 30\n",
        ),
    );
    let prerender = TelarManifest::load(&root).unwrap().telar.web.prerender;
    assert_eq!(
        prerender.surface(),
        Surface {
            width: 390,
            height: telar_protocol::DEFAULT_SURFACE.1
        }
    );
    assert_eq!(prerender.dead_links(), crate::DeadLinks::Deny);
    assert_eq!(prerender.wait(), 30);
    assert_eq!(crate::PrerenderSection::default().wait(), 10);
    assert_eq!(
        crate::PrerenderSection::default().dead_links(),
        crate::DeadLinks::Warn
    );
    let preferences = prerender.preferences();
    assert_eq!(
        preferences.color_scheme,
        Some(platform_core::ColorScheme::Dark)
    );
    assert_eq!(preferences.reduced_motion, None);
    assert_eq!(preferences.locales, [semantics_core::locale_tag!("es-CL")]);
    assert_eq!(preferences.regional.to_string(), "fw-mon-hc-h23");
    let readers = prerender.readers();
    assert_eq!(readers.len(), 1, "the page's own reader is not told again");
    assert_eq!(readers[0].len(), 1);
    assert_eq!(readers[0][0].surface.width, 1280);
    assert_eq!(readers[0][0].preferences, preferences);
}

#[test]
fn a_page_is_written_for_every_width_in_both_schemes_unless_the_project_says_so() {
    let readers = crate::PrerenderSection::default().readers();
    let narrowest = readers.iter().flatten().map(|reader| reader.surface.width);
    assert_eq!(narrowest.min(), Some(320));
    let (own, others) = readers.split_first().unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(
        own[0].preferences.color_scheme,
        Some(platform_core::ColorScheme::Dark)
    );
    assert!(others.iter().all(|readers| readers.len() == 2));
}

#[test]
fn a_prerender_table_with_no_reader_or_one_twice_is_refused() {
    for (name, table, key) in [
        ("none", "widths = []", "widths"),
        ("zero", "widths = [1280, 0]", "widths"),
        ("twice", "widths = [390, 1280, 390]", "widths"),
        ("no_scheme", "color_schemes = []", "color_schemes"),
        (
            "scheme_twice",
            "color_schemes = [\"dark\", \"dark\"]",
            "color_schemes",
        ),
    ] {
        let root = package(
            &format!("web_prerender_{name}"),
            Some(&format!("[telar.web.prerender]\n{table}\n")),
        );
        let error = TelarManifest::load(&root).unwrap_err().to_string();
        assert!(
            error.contains(&format!("[telar.web.prerender] {key}")),
            "{error}"
        );
    }
}

#[test]
fn a_prerender_color_scheme_no_reader_has_is_an_error_naming_it() {
    let root = package(
        "web_prerender_scheme",
        Some("[telar.web.prerender]\ncolor_schemes = [\"drak\"]\n"),
    );
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    assert!(error.contains("`drak`"), "{error}");
}

#[test]
fn the_prelude_is_read_normalized_and_in_order() {
    let root = package(
        "prelude",
        Some("[telar]\nprelude = [\"telar-components\", \"my_plugin::prelude\"]\n"),
    );
    let paths: Vec<String> = crate::resolve_prelude(&root)
        .expect("a valid prelude")
        .iter()
        .map(|entry| entry.path().to_string())
        .collect();
    assert_eq!(paths, ["telar_components", "my_plugin::prelude"]);
}

#[test]
fn a_package_that_declares_no_prelude_has_an_empty_one() {
    let root = package("no_prelude", Some("[telar]\nbackend = \"auto\"\n"));
    assert!(crate::resolve_prelude(&root).unwrap().is_empty());
    assert!(
        crate::resolve_prelude(&package("no_manifest", None))
            .unwrap()
            .is_empty()
    );
}

/// The error is on the `telar.toml` value, with its line, rather than on the generated `use` every `.rsx` of the package would otherwise fail on.
#[test]
fn a_prelude_entry_that_is_not_a_path_is_an_error_on_the_value() {
    let root = package(
        "bad_prelude",
        Some("[telar]\nbackend = \"auto\"\nprelude = [\"telar-components\", \"not a path\"]\n"),
    );
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    assert!(error.contains(MANIFEST_FILENAME), "{error}");
    assert!(error.contains("line 3"), "{error}");
    assert!(
        error.contains("\"not a path\" is not a Rust path"),
        "{error}"
    );
    assert!(crate::resolve_prelude(&root).is_err());
}

#[test]
fn a_prelude_naming_one_crate_twice_is_an_error() {
    let root = package(
        "twice_prelude",
        Some("[telar]\nprelude = [\"telar-components\", \"telar_components\"]\n"),
    );
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    assert!(error.contains("more than once"), "{error}");
}

/// A workspace may share a prelude, and a package that does not depend on one of its crates has to be able to say so: an empty list is a declaration, not an absence.
#[test]
fn a_package_inherits_the_workspace_prelude_unless_it_declares_its_own() {
    let root = std::env::temp_dir().join(format!("telar_inherit_prelude_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let package_root = root.join("apps/site");
    std::fs::create_dir_all(&package_root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar]\nprelude = [\"telar-components\"]\n",
    )
    .unwrap();
    let declared = |manifest: &str| {
        std::fs::write(package_root.join(MANIFEST_FILENAME), manifest).unwrap();
        crate::resolve_prelude(&package_root)
            .unwrap()
            .iter()
            .map(|entry| entry.path().to_string())
            .collect::<Vec<_>>()
    };

    let inherited = declared("[telar]\nbackend = \"auto\"\n");
    let own = declared("[telar]\nprelude = [\"my-plugin\"]\n");
    let none = declared("[telar]\nprelude = []\n");
    let files = TelarManifest::files(&package_root);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(inherited, ["telar_components"]);
    assert_eq!(own, ["my_plugin"]);
    assert!(none.is_empty());
    assert_eq!(
        files,
        [
            package_root.join(MANIFEST_FILENAME),
            root.join(MANIFEST_FILENAME)
        ]
    );
}

#[test]
fn a_package_that_says_nothing_is_not_a_library() {
    let root = package("not_library", Some("[telar]\nbackend = \"auto\"\n"));
    let manifest = TelarManifest::load(&root).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert!(!manifest.telar.library);
}

#[test]
fn a_package_declares_itself_a_library() {
    let root = package("library", Some("[telar]\nlibrary = true\n"));
    let manifest = TelarManifest::load(&root).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert!(manifest.telar.library);
}

/// A library cannot know the theme type of the application it is compiled into, so naming one would compile its `$theme` against a type no consumer has.
#[test]
fn a_library_that_names_a_theme_is_an_error_naming_the_key() {
    let root = package(
        "library_theme",
        Some("[telar]\nlibrary = true\ntheme = \"crate::KitTheme\"\n"),
    );
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    let _ = std::fs::remove_dir_all(&root);
    assert!(error.contains("theme = \"crate::KitTheme\""), "{error}");
    assert!(error.contains("[telar] library"), "{error}");
    assert!(error.contains("ThemeTokens"), "{error}");
}

#[test]
fn an_application_may_name_its_theme() {
    let root = package("app_theme", Some("[telar]\ntheme = \"crate::AppTheme\"\n"));
    let manifest = TelarManifest::load(&root).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(manifest.telar.theme.as_deref(), Some("crate::AppTheme"));
}

/// A workspace manifest is shared by its applications too, so `library` in it describes the workspace's own package at most and never a member's.
#[test]
fn a_package_never_inherits_library_from_its_workspace() {
    let root = std::env::temp_dir().join(format!("telar_inherit_library_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let with_own = root.join("plugins/kit");
    let without_own = root.join("apps/site");
    std::fs::create_dir_all(&with_own).unwrap();
    std::fs::create_dir_all(&without_own).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar]\nlibrary = true\nbackend = \"software\"\n",
    )
    .unwrap();
    std::fs::write(
        with_own.join(MANIFEST_FILENAME),
        "[telar]\nbackend = \"auto\"\n",
    )
    .unwrap();

    let own = TelarManifest::load(&with_own).unwrap();
    let inherited = TelarManifest::load(&without_own).unwrap();
    let _ = std::fs::remove_dir_all(&root);

    assert!(!own.telar.library);
    assert!(!inherited.telar.library);
    assert_eq!(inherited.telar.backend, Some(RendererChoice::Software));
}

/// A library ships an artifact transpiled against its own manifest, so a workspace above it — its own while it is developed, or an application's once a copy is vendored into one — must not change what any reader answers for it.
#[test]
fn a_library_inherits_nothing_from_a_workspace_above_it() {
    let root = std::env::temp_dir().join(format!("telar_library_vendored_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let vendored = root.join("vendor/kit");
    std::fs::create_dir_all(&vendored).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"app\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar]\nbackend = \"software\"\ntheme = \"app::Theme\"\nprelude = [\"telar-components\"]\nassets = \"art\"\n\n[telar.i18n]\ndefault_locale = \"es\"\n",
    )
    .unwrap();
    std::fs::write(
        vendored.join("Cargo.toml"),
        "[package]\nname = \"kit\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        vendored.join(MANIFEST_FILENAME),
        "[telar]\nlibrary = true\n",
    )
    .unwrap();

    let telar = TelarManifest::load(&vendored).unwrap().telar;
    let prelude = crate::resolve_prelude(&vendored).unwrap();
    let theme = crate::theme_type_in_config(&telar);
    let assets = crate::assets_root(&vendored).unwrap();
    let files = TelarManifest::files(&vendored);
    let _ = std::fs::remove_dir_all(&root);

    assert!(telar.library);
    assert_eq!(telar.backend, None);
    assert_eq!(telar.theme, None);
    assert!(prelude.is_empty());
    assert_eq!(theme, None);
    assert_eq!(assets, vendored.join("assets"));
    assert_eq!(telar.default_locale(), None);
    assert_eq!(files, [vendored.join(MANIFEST_FILENAME)]);
}

/// What a library declares is still its own to declare: the rule drops the inheritance, not the keys.
#[test]
fn a_library_keeps_the_keys_it_declares_itself() {
    let root = std::env::temp_dir().join(format!("telar_library_member_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let member = root.join("plugins/kit");
    std::fs::create_dir_all(&member).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar]\nbackend = \"software\"\nprelude = [\"telar-components\"]\n",
    )
    .unwrap();
    std::fs::write(
        member.join(MANIFEST_FILENAME),
        "[telar]\nlibrary = true\nprelude = [\"telar-navigate\"]\n",
    )
    .unwrap();

    let telar = TelarManifest::load(&member).unwrap().telar;
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(telar.backend, None);
    let prelude: Vec<&str> = telar.prelude().iter().map(PreludeEntry::path).collect();
    assert_eq!(prelude, ["telar_navigate"]);
}

#[test]
fn a_manifest_that_is_a_directory_is_an_error_naming_it() {
    let root = package("directory", None);
    std::fs::create_dir(root.join(MANIFEST_FILENAME)).unwrap();
    let error = TelarManifest::load(&root).unwrap_err();
    assert!(matches!(error, ManifestError::Unreadable { .. }));
    assert!(error.to_string().contains(MANIFEST_FILENAME), "{error}");
}

#[test]
fn a_manifest_that_is_not_utf8_is_an_error_naming_it() {
    let root = package("utf16", None);
    let utf16: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain("[telar]\n".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    std::fs::write(root.join(MANIFEST_FILENAME), utf16).unwrap();
    let error = TelarManifest::load(&root).unwrap_err();
    assert!(matches!(error, ManifestError::Unreadable { .. }));
    assert!(error.to_string().contains(MANIFEST_FILENAME), "{error}");
}

#[test]
fn the_files_a_build_tracks_leave_out_a_manifest_that_is_not_a_file() {
    let root = package("files_tolerant", None);
    std::fs::create_dir(root.join(MANIFEST_FILENAME)).unwrap();
    assert!(TelarManifest::files(&root).is_empty());
}

#[test]
fn an_application_that_names_no_id_is_known_by_its_package() {
    let telar = TelarSection::default();
    assert_eq!(telar.known_as("my-app").as_str(), "com.example.myapp");
}

#[test]
fn an_id_the_system_could_not_use_is_an_error_naming_the_key() {
    let root = package("bad_app_id", Some("[telar]\napp_id = \"notes\"\n"));
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    let _ = std::fs::remove_dir_all(&root);
    assert!(error.contains("app_id"), "{error}");
    assert!(error.contains("org.example.Notes"), "{error}");
}

#[test]
fn a_library_that_names_an_id_is_an_error_naming_the_key() {
    let root = package(
        "library_app_id",
        Some("[telar]\nlibrary = true\napp_id = \"org.example.Kit\"\n"),
    );
    let error = TelarManifest::load(&root).unwrap_err().to_string();
    let _ = std::fs::remove_dir_all(&root);
    assert!(error.contains("app_id = \"org.example.Kit\""), "{error}");
    assert!(error.contains("[telar] library"), "{error}");
}

#[test]
fn a_package_never_inherits_the_id_of_its_workspace() {
    let root = std::env::temp_dir().join(format!("telar_inherit_app_id_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (with_own, without_own) = (root.join("apps/notes"), root.join("apps/site"));
    std::fs::create_dir_all(&with_own).unwrap();
    std::fs::create_dir_all(&without_own).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    std::fs::write(
        root.join(MANIFEST_FILENAME),
        "[telar]\napp_id = \"org.example.Suite\"\nbackend = \"software\"\n",
    )
    .unwrap();
    std::fs::write(
        with_own.join(MANIFEST_FILENAME),
        "[telar]\nbackend = \"auto\"\n",
    )
    .unwrap();

    let ids = [&root, &with_own, &without_own].map(|dir| {
        let telar = TelarManifest::load(dir).unwrap().telar;
        telar.app_id.map(|id| id.to_string())
    });
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(ids, [Some("org.example.Suite".to_string()), None, None]);
}
