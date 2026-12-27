use std::collections::BTreeMap;
use std::time::SystemTime;

use telar_project::{BuildFlavor, read_build_index};

use super::super::bake::bake_sources;
use super::super::transpile::transpile_sources;
use super::super::watch::WatchSet;
use super::*;

const READS_NEWER: &str =
    "[package.metadata.telar.artifact-formats]\nassets = 1000\nbuild = 1000\ncatalog = 1000\n";
const READS_OLDER: &str =
    "[package.metadata.telar.artifact-formats]\nassets = 1\nbuild = 1\ncatalog = 1\n";
const DECLARES_NOTHING: &str = "";

/// Two workspaces side by side: an application, and the library it takes by path, neither ever transpiled.
struct Workspaces {
    root: tempfile::TempDir,
}

impl Workspaces {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let this = Self { root };
        this.write(
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n\n[workspace]\n",
        );
        this.library("kit", "badge");
        this.write("app/src/lib.rs", "telar::rsx_modules!();\n");
        this.write("app/src/home.rsx", "[view]\ntext \"home\"\n");
        this
    }

    /// A library in a workspace of its own, with one component, `component`.
    fn library(&self, name: &str, component: &str) {
        self.write(
            &format!("{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n"
            ),
        );
        self.write(&format!("{name}/telar.toml"), "[telar]\nlibrary = true\n");
        self.write(&format!("{name}/src/lib.rs"), "telar::rsx_modules!();\n");
        self.write(
            &format!("{name}/src/{component}.rsx"),
            &format!("[view]\ntext \"{component}\"\n"),
        );
    }

    fn path(&self, file: &str) -> PathBuf {
        self.root.path().canonicalize().unwrap().join(file)
    }

    fn write(&self, file: &str, contents: &str) {
        let path = self.path(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }

    fn prepare(&self) -> bool {
        let sources = BuildSources::of(&self.path("app"));
        sources.writer().is_ok_and(|writer| {
            let baked = bake_sources(&sources, writer);
            transpile_sources(&sources, writer) && baked
        })
    }

    /// Gives the application a `telar` of its own, whose manifest declares `formats`.
    fn takes_telar(&self, formats: &str) {
        self.write(
            "telar/Cargo.toml",
            &format!(
                "[package]\nname = \"telar\"\nversion = \"{}\"\nedition = \"2024\"\n{formats}\n[workspace]\n",
                env!("CARGO_PKG_VERSION")
            ),
        );
        self.write("telar/src/lib.rs", "");
        self.write(
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\nkit = { path = \"../kit\" }\ntelar = { path = \"../telar\" }\n\n[workspace]\n",
        );
    }

    fn badge(&self) -> String {
        let generated = telar_project::generated_dir(&self.path("kit"), BuildFlavor::Plain);
        std::fs::read_to_string(generated.join("badge.rs")).unwrap_or_default()
    }

    /// Every file of the library with when it was last written.
    fn kit_files(&self) -> BTreeMap<PathBuf, SystemTime> {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.path("kit")];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                match path.is_dir() {
                    true => pending.push(path),
                    false => {
                        let written = path.metadata().unwrap().modified().unwrap();
                        files.insert(path, written);
                    }
                }
            }
        }
        files
    }
}

#[test]
fn a_library_taken_by_path_is_transpiled_when_its_artifact_is_missing_and_when_it_is_stale() {
    let workspaces = Workspaces::new();

    assert!(workspaces.prepare());
    assert!(
        read_build_index(&workspaces.path("app"), BuildFlavor::Plain).is_some(),
        "the application itself"
    );
    assert!(
        workspaces.badge().contains("\"badge\""),
        "{}",
        workspaces.badge()
    );

    workspaces.write("kit/src/badge.rsx", "[view]\ntext \"edited\"\n");
    assert!(workspaces.prepare());
    assert!(
        workspaces.badge().contains("\"edited\""),
        "{}",
        workspaces.badge()
    );
}

/// `cargo telar dev` and `cargo telar preview` turn on features the application leaves off, and the libraries behind them are compiled all the same.
#[test]
fn a_library_behind_a_feature_that_is_off_is_transpiled_too() {
    let workspaces = Workspaces::new();
    workspaces.library("tools", "panel");
    workspaces.write(
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\ntools = { path = \"../tools\", optional = true }\n\n[workspace]\n",
    );

    assert!(workspaces.prepare());

    assert!(read_build_index(&workspaces.path("tools"), BuildFlavor::Plain).is_some());
}

/// What a bake reads is the bake's to say, so every edit it would answer in the library's own workspace is answered from the application.
#[test]
fn every_edit_a_bake_reads_reaches_the_artifact_of_a_library_taken_by_path() {
    const RUNTIME: &str =
        "[telar]\nlibrary = true\n\n[telar.icons]\nmode = \"runtime\"\nsvg = \"icons\"\n";
    const BAKED: &str =
        "[telar]\nlibrary = true\n\n[telar.icons]\nmode = \"baked\"\nsvg = \"icons\"\n";
    let svg = |path: &str| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><path d=\"{path}\"/></svg>"
        )
    };
    let workspaces = Workspaces::new();
    let artifact = |file: &str| {
        std::fs::read_to_string(workspaces.path("kit/.telar").join(file)).unwrap_or_default()
    };
    let write = |file: &str, contents: &str| workspaces.write(&format!("kit/{file}"), contents);
    write("telar.toml", RUNTIME);
    write("icons/own/corner.svg", &svg("M0 0h8v8z"));
    write(
        "src/lib.rs",
        "telar::rsx_modules!();\n\nfn corner() { let _ = telar_icons::icon!(\"own:corner\"); }\n",
    );
    assert!(workspaces.prepare());
    assert!(!artifact("assets.json").contains("own:corner"));

    write("telar.toml", BAKED);
    assert!(workspaces.prepare());
    let first = artifact("assets.json");
    assert!(first.contains("own:corner"), "the icons are baked: {first}");

    write("icons/own/corner.svg", &svg("M0 0h4v4z"));
    assert!(workspaces.prepare());
    assert_ne!(artifact("assets.json"), first, "an icon was redrawn");

    write("locales/en.toml", "greeting = \"Hello\"\n");
    assert!(workspaces.prepare());
    assert!(artifact("i18n.rs").contains("Hello"), "the first locale");

    write("locales/es.toml", "greeting = \"Hola\"\n");
    assert!(workspaces.prepare());
    assert!(artifact("i18n.rs").contains("Hola"), "a second locale");

    std::fs::remove_file(workspaces.path("kit/locales/es.toml")).unwrap();
    assert!(workspaces.prepare());
    assert!(!artifact("i18n.rs").contains("Hola"), "a locale removed");
}

/// A package cargo packed carries its artifact without everything it was baked from, so it is compiled as it ships even when its sources no longer match, and the build says who can fix it.
#[test]
fn a_library_unpacked_from_its_package_is_never_written_to() {
    let workspaces = Workspaces::new();
    let manifest = std::fs::read_to_string(workspaces.path("kit/Cargo.toml")).unwrap();
    workspaces.write(
        "kit/Cargo.toml",
        &format!("# THIS FILE IS AUTOMATICALLY GENERATED BY CARGO\n#\n{manifest}"),
    );
    let before = workspaces.kit_files();

    assert!(workspaces.prepare());

    assert_eq!(workspaces.kit_files(), before);
}

/// An artifact rewritten as it was would rebuild the library and wake every watcher on it, so nothing about one that is up to date is written.
#[test]
fn a_library_whose_artifact_is_up_to_date_is_not_written_to() {
    let workspaces = Workspaces::new();
    assert!(workspaces.prepare());
    let before = workspaces.kit_files();

    assert!(workspaces.prepare());

    assert_eq!(workspaces.kit_files(), before);
}

#[test]
fn a_library_that_does_not_transpile_fails_the_run_of_the_application_taking_it() {
    let workspaces = Workspaces::new();
    workspaces.write("kit/src/badge.rsx", "[view]\ntext \"open\n");

    assert!(!workspaces.prepare());
    assert!(
        telar_project::read_build_failure(&workspaces.path("kit"), BuildFlavor::Plain).is_some(),
        "the build of the library says why"
    );
}

/// `cargo telar dev` rebuilds on an edit to the library, which it transpiles.
#[test]
fn an_edit_to_a_library_taken_by_path_is_watched_like_the_applications() {
    let workspaces = Workspaces::new();

    let watched = WatchSet::collect(&workspaces.path("app")).unwrap();

    for file in ["app/src/home.rsx", "kit/src/badge.rsx", "kit/telar.toml"] {
        let event = notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
            .add_path(workspaces.path(file));
        assert!(
            super::super::watch::WatchScope::wants(&watched, &event),
            "{file}"
        );
    }
}

/// Two projects that take one library by path share its `.telar/`, so a CLI that wrote what the `telar` beside it does not read would leave a library neither can build.
#[test]
fn a_cli_whose_formats_the_telar_of_the_project_does_not_read_writes_nothing() {
    for telar in [READS_NEWER, READS_OLDER, DECLARES_NOTHING] {
        let workspaces = Workspaces::new();
        workspaces.takes_telar(telar);
        let before = workspaces.kit_files();

        assert!(!workspaces.prepare(), "{telar}");

        assert_eq!(workspaces.kit_files(), before, "{telar}");
        assert!(!workspaces.path("app/.telar").exists(), "{telar}");
    }
}
