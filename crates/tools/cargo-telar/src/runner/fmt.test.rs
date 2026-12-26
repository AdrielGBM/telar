use super::*;

fn write(root: &Path, relative: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "").unwrap();
}

fn collected(root: &Path, scope: &Path) -> Vec<String> {
    let mut found = Vec::new();
    collect(scope, &mut found);
    found.sort();
    found
        .iter()
        .map(|path| telar_project::relative_slashed(path, root).unwrap())
        .collect()
}

#[test]
fn only_the_sources_cargo_compiles_are_collected() {
    let root = std::env::temp_dir().join(format!("cargo_telar_fmt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for file in [
        "Cargo.toml",
        "build.rs",
        "src/lib.rs",
        "src/page.rsx",
        "src/.telar/generated.rs",
        "tests/it.rs",
        "examples/demo.rs",
        "golden/page.rs",
        "scratch/notes.rs",
        "target/debug/out.rs",
        "custom/main.rs",
        "member/Cargo.toml",
        "member/src/lib.rs",
        "member/golden/page.rs",
    ] {
        write(&root, file);
    }
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"p\"\n[[bin]]\nname = \"b\"\npath = \"custom/main.rs\"\n",
    )
    .unwrap();

    let everything = [
        "build.rs",
        "custom/main.rs",
        "examples/demo.rs",
        "member/src/lib.rs",
        "src/lib.rs",
        "src/page.rsx",
        "tests/it.rs",
    ];
    assert_eq!(collected(&root, &root), everything);
    assert_eq!(
        collected(&root, &root.join("member")),
        ["member/src/lib.rs"]
    );
    assert_eq!(
        collected(&root, &root.join("src")),
        ["src/lib.rs", "src/page.rsx"]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn what_cannot_be_formatted_is_told_and_the_rest_of_the_file_is_formatted() {
    let root = std::env::temp_dir().join(format!("cargo_telar_fmt_told_{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let format = |source: &str| {
        let path = root.join("page.rsx");
        std::fs::write(&path, source).unwrap();
        let outcome = format_file(&path, false);
        let written = std::fs::read_to_string(&path).unwrap();
        (written, outcome)
    };

    let (written, outcome) = format("[logic]\nlet = 1;\n\n[view]\ncol   gap:8\n");
    assert_eq!(written, "[logic]\nlet = 1;\n\n[view]\ncol gap:8\n");
    assert!(outcome.changed);
    assert!(
        matches!(&outcome.faults[..], [fault] if fault.contains("`[logic]` at line 2") && fault.contains("expected pattern")),
        "{:?}",
        outcome.faults
    );

    let no_document = "stray text\n[view]\ncol   gap:8\n";
    let (written, outcome) = format(no_document);
    assert_eq!(written, no_document);
    assert!(!outcome.changed);
    assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    let _ = std::fs::remove_dir_all(&root);
}
