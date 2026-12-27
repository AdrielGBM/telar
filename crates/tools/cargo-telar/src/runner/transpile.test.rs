use std::path::{Path, PathBuf};

use telar_project::BuildFlavor;

use super::transpile_package;

fn package(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cargo_telar_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    root
}

/// The reason the macro cannot produce on its own: left behind with the source's location, for every flavor, so whichever one a build reads can say it.
#[test]
fn every_refused_source_is_recorded_for_the_macro_to_report() {
    let root = package("refused");
    let broken = root.join("src").join("broken.rsx");
    std::fs::write(&broken, "[view]\ncol\n    text \"oops\n").unwrap();
    let worse = root.join("src").join("worse.rsx");
    std::fs::write(&worse, "[view]\nbox stroke_width:\n    text \"a\" \"b\"\n").unwrap();
    std::fs::write(root.join("src/fine.rsx"), "[view]\ntext \"a\"\n").unwrap();

    let transpiled = transpile_package(
        &root,
        &telar_project::ArtifactWriter::for_this_build("test", "0.0.0"),
    );

    assert!(!transpiled.clean);
    assert_eq!(
        transpiled.refused.into_iter().collect::<Vec<_>>(),
        [broken.clone(), worse.clone()],
        "each file once, whatever the flavors"
    );

    for flavor in BuildFlavor::ALL {
        let failure = telar_project::read_build_failure(&root, flavor)
            .unwrap_or_else(|| panic!("{flavor:?} left no failure"));
        let [first, second] = failure.refused.as_slice() else {
            panic!("{flavor:?} records both files: {failure:?}");
        };
        for (refusal, file, line) in [(first, &broken, 3), (second, &worse, 3)] {
            assert_eq!(
                refusal
                    .source
                    .as_ref()
                    .map(|source| Path::new(&source.path)),
                file.file_name().map(Path::new)
            );
            assert!(
                refusal
                    .message
                    .starts_with(&format!("{}:{line}:", file.display())),
                "{}",
                refusal.message
            );
        }
        assert!(first.message.contains("unterminated"), "{}", first.message);
        assert!(telar_project::read_build_index(&root, flavor).is_none());
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// A fixed source must stop being blamed: the record is cleared by the run that succeeds.
#[test]
fn a_run_that_succeeds_clears_the_record() {
    let root = package("cleared");
    let source = root.join("src/home.rsx");
    std::fs::write(&source, "[view]\ncol\n    text \"oops\n").unwrap();
    assert!(
        !transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );

    std::fs::write(&source, "[view]\ntext \"fine\"\n").unwrap();
    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );

    for flavor in BuildFlavor::ALL {
        assert!(telar_project::read_build_failure(&root, flavor).is_none());
        assert!(telar_project::read_build_index(&root, flavor).is_some());
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// What makes an edited prelude reach the build: every run re-reads `telar.toml`, rewrites the output with the new globs, and records the prelude the macro will compare against the key.
#[test]
fn a_changed_prelude_is_transpiled_into_every_flavor() {
    let root = package("prelude");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    let manifest = root.join(telar_project::MANIFEST_FILENAME);

    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    for flavor in BuildFlavor::ALL {
        assert!(
            telar_project::read_build_index(&root, flavor)
                .unwrap()
                .prelude
                .is_empty()
        );
    }

    std::fs::write(&manifest, "[telar]\nprelude = [\"telar-components\"]\n").unwrap();
    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    let declared = telar_project::resolve_prelude(&root).unwrap();
    for flavor in BuildFlavor::ALL {
        let index = telar_project::read_build_index(&root, flavor).unwrap();
        assert_eq!(index.prelude, ["telar_components"], "{flavor:?}");
        let output =
            std::fs::read_to_string(telar_project::generated_dir(&root, flavor).join("home.rs"))
                .unwrap();
        assert!(
            output.contains("#[allow(unused_imports)] use telar_components::*;\n"),
            "{output}"
        );
        let telar = telar_project::TelarManifest::load(&root).unwrap().telar;
        telar_project::BuildIndex::for_build(&telar_project::BuildRequest {
            package_dir: &root,
            flavor,
            theme: None,
            prelude: &declared,
            telar_version: "0.0.0",
            assets: &telar_project::AssetContext::load(&root, &telar, "0.0.0"),
        })
        .unwrap();
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// A prelude that cannot be read is the run's failure, said once, rather than a transpile against no prelude that fails on every tag the missing crates provide.
#[test]
fn an_unreadable_prelude_fails_the_run() {
    let root = package("bad_prelude");
    std::fs::write(root.join("src/home.rsx"), "[view]\ntext \"a\"\n").unwrap();
    std::fs::write(
        root.join(telar_project::MANIFEST_FILENAME),
        "[telar]\nprelude = [\"not a path\"]\n",
    )
    .unwrap();

    assert!(
        !transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    for flavor in BuildFlavor::ALL {
        assert!(telar_project::read_build_index(&root, flavor).is_none());
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// A library is compiled as a dependency from its Plain output whatever the application's build asked for, and selected from the flavor it asked for, so every flavor is written for it — each with the module tree that wires it, whose modules a library keeps to itself.
#[test]
fn a_library_member_gets_every_flavor_and_its_module_tree() {
    let root = package("library");
    std::fs::write(
        root.join(telar_project::MANIFEST_FILENAME),
        "[telar]\nlibrary = true\n",
    )
    .unwrap();
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    std::fs::write(root.join("src/card.rsx"), "[view]\ntext \"a\"\n").unwrap();

    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    for flavor in BuildFlavor::ALL {
        assert!(
            telar_project::read_build_index(&root, flavor).is_some(),
            "{flavor:?}"
        );
        let tree = telar_project::ModuleTree::discover(
            &root.join("src"),
            &telar_project::generated_dir(&root, flavor),
            flavor.site_file_name(),
            telar_project::ModuleVisibility::Crate,
        );
        assert_eq!(tree.first_difference(), None, "{flavor:?}");
    }
    let site = std::fs::read_to_string(root.join("src/.telar/modules.rs")).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        site,
        "#[path = \"../../.telar/build/card.rs\"] pub(crate) mod card;\n"
    );
}

/// The macro used to sweep and now writes nothing, so a renamed `.rsx` leaves its old output for this to remove — without touching the module tree written beside it.
#[test]
fn output_of_a_removed_source_is_swept_and_the_tree_kept() {
    let root = package("sweep");
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    std::fs::create_dir_all(root.join("src/core")).unwrap();
    std::fs::write(root.join("src/core/old.rsx"), "[view]\ntext \"a\"\n").unwrap();
    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    let generated = telar_project::generated_dir(&root, BuildFlavor::Plain);
    assert!(generated.join("core/old.rs").is_file());

    std::fs::rename(root.join("src/core/old.rsx"), root.join("src/core/new.rsx")).unwrap();
    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    let old = generated.join("core/old.rs").exists();
    let new = generated.join("core/new.rs").is_file();
    let tree = generated
        .join(telar_project::MODULE_TREE_DIR)
        .join("core.rs")
        .is_file();
    let _ = std::fs::remove_dir_all(&root);
    assert!(!old && new && tree, "old {old}, new {new}, tree {tree}");
}

/// A crate that wires only hand-written modules and a catalog still invokes the macro, so it still needs a tree, and an index that says which build wrote it.
#[test]
fn a_member_without_markup_that_invokes_the_macro_gets_a_tree_and_an_index_of_no_sources() {
    let root = package("no_markup");
    std::fs::write(root.join("src/lib.rs"), "telar::rsx_modules!();\n").unwrap();
    std::fs::write(root.join("src/util.rs"), "").unwrap();
    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    let site = std::fs::read_to_string(root.join("src/.telar/modules.rs")).ok();
    let index = telar_project::read_build_index(&root, BuildFlavor::Plain);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        site.as_deref(),
        Some("#[path = \"../util.rs\"] pub mod util;\n")
    );
    let index = index.expect("the tree is generated, so it has a writer");
    assert_eq!(index.producer, "test");
    assert!(index.entries.is_empty());
}

#[test]
fn a_member_that_never_invokes_the_macro_is_left_alone() {
    let root = package("untouched");
    std::fs::write(root.join("src/lib.rs"), "pub mod util;\n").unwrap();
    std::fs::write(root.join("src/util.rs"), "").unwrap();
    assert!(
        transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );
    let site = root.join("src/.telar").exists();
    let telar = root.join(".telar").exists();
    let _ = std::fs::remove_dir_all(&root);
    assert!(!site && !telar);
}

/// A `.rsx` nothing can place fails the run, so it is named before a build compiles around it; the tree still carries the error for the build that follows.
#[test]
fn a_rsx_nothing_can_place_fails_the_run() {
    let root = package("unplaced");
    std::fs::create_dir_all(root.join("src/keymap")).unwrap();
    std::fs::write(
        root.join("src/lib.rs"),
        "telar::rsx_modules!();\nmod keymap;\n",
    )
    .unwrap();
    std::fs::write(root.join("src/keymap.rs"), "").unwrap();
    std::fs::write(root.join("src/keymap/help.rsx"), "[view]\ncol\n").unwrap();
    let ok = transpile_package(
        &root,
        &telar_project::ArtifactWriter::for_this_build("test", "0.0.0"),
    )
    .clean;
    let site = std::fs::read_to_string(root.join("src/.telar/modules.rs")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&root);
    assert!(!ok);
    assert!(
        site.contains("compile_error!(\"src/keymap/help.rsx cannot be placed"),
        "{site}"
    );
}

#[test]
fn a_telar_toml_that_does_not_load_fails_the_member_instead_of_transpiling_with_defaults() {
    let root = package("broken_manifest");
    std::fs::write(root.join("src/home.rsx"), "[view]\ncol\n    text \"hi\"\n").unwrap();
    std::fs::write(
        root.join(telar_project::MANIFEST_FILENAME),
        "[telar]\nlibary = true\n",
    )
    .unwrap();

    assert!(
        !transpile_package(
            &root,
            &telar_project::ArtifactWriter::for_this_build("test", "0.0.0")
        )
        .clean
    );

    for flavor in BuildFlavor::ALL {
        assert!(
            telar_project::read_build_index(&root, flavor).is_none(),
            "{flavor:?} was transpiled against the default manifest"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// A session left running across a rebuild of this executable would write the old transpiler's output over the new one's.
#[test]
fn a_rebuilt_executable_is_outdated_and_an_untouched_one_is_not() {
    let root = package("own_build");
    let exe = root.join("cargo-telar");
    std::fs::write(&exe, "first build").unwrap();
    let build = super::OwnBuild::read(exe.clone()).unwrap();
    assert_eq!(build.outdated(), None);

    let file = std::fs::File::options().write(true).open(&exe).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
        .unwrap();
    let reason = build
        .outdated()
        .expect("a rewritten executable is outdated");
    assert!(reason.contains("restart"), "{reason}");

    std::fs::remove_file(&exe).unwrap();
    assert!(
        build.outdated().is_some(),
        "so is one replaced by a new file"
    );

    let _ = std::fs::remove_dir_all(&root);
}
