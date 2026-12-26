use super::*;

/// A package whose `src/features/card.rsx` reads `source`, transpiled from `transpiled` with a handle at each of `handles`.
fn package(
    name: &str,
    source: &str,
    transpiled: &str,
    handles: Vec<std::ops::Range<usize>>,
) -> PathBuf {
    let root = std::env::temp_dir().join(format!("telar_rsx_source_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src/features")).unwrap();
    std::fs::write(root.join("src/features/card.rsx"), source).unwrap();
    let index = BuildIndex {
        format: telar_project::BUILD_ARTIFACT_FORMAT,
        producer: "test".to_string(),
        telar_version: crate::ARTIFACT_TELAR_VERSION.to_string(),
        theme: None,
        prelude: Vec::new(),
        uses_assets: false,
        entries: vec![telar_project::BuildEntry {
            source: "features/card.rsx".to_string(),
            hash: telar_project::content_hash(transpiled.as_bytes()),
            output_hash: String::new(),
            previews: false,
            handles,
        }],
    };
    telar_project::write_build_index(&root, BuildFlavor::Plain, &index).unwrap();
    root
}

fn expanded(module: &str, root: &Path) -> Result<String, String> {
    let module = syn::parse_str(module).unwrap();
    expand_in(&module, root, BuildFlavor::Plain)
        .map(|tokens| tokens.to_string())
        .map_err(|error| error.to_string())
}

#[test]
fn a_module_expands_to_its_file_and_the_handles_its_transpile_found() {
    let source = "[view]\ndialog open:open title:title\n";
    let root = package("found", source, source, vec![19..23, 30..35]);
    let expanded = expanded("crate::features::card", &root).unwrap();
    assert!(expanded.contains("include_str ! ("), "{expanded}");
    assert!(expanded.contains("card.rsx"), "{expanded}");
    assert!(
        expanded.contains("19usize .. 23usize , 30usize .. 35usize"),
        "{expanded}"
    );
}

#[test]
fn a_source_edited_since_its_transpile_is_refused_with_the_command_that_answers() {
    let root = package(
        "stale",
        "[view]\ntext \"b\"\n",
        "[view]\ntext \"a\"\n",
        Vec::new(),
    );
    let refused = expanded("crate::features::card", &root).unwrap_err();
    assert!(refused.contains("src/features/card.rsx"), "{refused}");
    assert!(refused.contains("cargo telar transpile"), "{refused}");
}

#[test]
fn a_module_of_no_file_or_not_from_the_root_is_refused() {
    let root = package("absent", "", "", Vec::new());
    let refused = expanded("crate::features::tile", &root).unwrap_err();
    assert!(refused.contains("src/features/tile.rsx"), "{refused}");
    let refused = expanded("features::card", &root).unwrap_err();
    assert!(refused.contains("from the crate's root"), "{refused}");
}
