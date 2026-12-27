use super::*;

fn telar_declaring(metadata: serde_json::Value) -> ResolvedTelar {
    ResolvedTelar::in_metadata(&serde_json::json!({
        "packages": [
            { "name": "telar-macros", "version": "9.0.0" },
            {
                "name": "telar",
                "version": "1.2.3",
                "manifest_path": "/registry/telar-1.2.3/Cargo.toml",
                "metadata": metadata,
            },
        ]
    }))
    .expect("the graph names telar")
}

fn declared(formats: &ArtifactFormats) -> serde_json::Value {
    serde_json::json!({ "telar": { "artifact-formats": formats } })
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("telar_handshake_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What `telar` tells a tool it reads is written by hand beside constants that change, so nothing but this keeps the two together.
#[test]
fn telar_declares_the_formats_this_build_reads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../telar");
    let manifest = crate::CargoManifest::read(&dir).expect("telar has a manifest");
    let telar = ResolvedTelar::at(&dir, &manifest, "0.0.0".to_string());
    assert_eq!(telar.formats, Some(ArtifactFormats::current()));
}

#[test]
fn a_graph_without_telar_resolves_none() {
    assert_eq!(
        ResolvedTelar::in_metadata(&serde_json::json!({ "packages": [] })),
        None
    );
}

#[test]
fn a_telar_that_reads_what_this_build_writes_is_written_for() {
    let telar = telar_declaring(declared(&ArtifactFormats::current()));
    let writer = ArtifactWriter::new("tool 1.0.0", &telar).unwrap();
    assert_eq!(writer.telar_version(), "1.2.3");
    assert_eq!(writer.producer(), "tool 1.0.0");
}

/// One format apart in either direction, one artifact more or fewer, or none declared at all: each is a `telar` that would refuse what this build writes.
#[test]
fn a_telar_of_other_formats_is_refused_naming_both_sides_and_its_cli() {
    let current = ArtifactFormats::current();
    let changed = |change: &dyn Fn(&mut BTreeMap<String, u32>)| {
        let mut formats = current.clone();
        change(&mut formats.0);
        formats
    };
    let newer = changed(&|formats| *formats.get_mut("assets").unwrap() += 1);
    let older = changed(&|formats| *formats.get_mut("build").unwrap() -= 1);
    let more = changed(&|formats| {
        formats.insert("shaders".to_string(), 1);
    });
    let fewer = changed(&|formats| {
        formats.remove("catalog");
    });
    for formats in [newer, older, more, fewer] {
        let refused = ArtifactWriter::new("tool 1.0.0", &telar_declaring(declared(&formats)))
            .expect_err("the formats differ");
        let message = refused.to_string();
        for part in [
            "tool 1.0.0",
            "1.2.3",
            &current.to_string(),
            &formats.to_string(),
        ] {
            assert!(message.contains(part), "{part}: {message}");
        }
        assert_eq!(
            refused.install_command(Tool::Cli),
            "cargo install cargo-telar --version 1.2.3"
        );
    }
    for metadata in [
        serde_json::Value::Null,
        serde_json::json!({ "docs": { "rs": {} } }),
    ] {
        let refused = ArtifactWriter::new("tool 1.0.0", &telar_declaring(metadata))
            .expect_err("nothing is declared");
        assert!(refused.to_string().contains("before a telar declared"));
    }
}

#[test]
fn the_tools_of_a_checkout_are_installed_from_it() {
    let root = scratch("checkout");
    for package in [
        "crates/telar",
        "crates/tools/cargo-telar",
        "crates/tools/telar-analyzer",
    ] {
        std::fs::create_dir_all(root.join(package)).unwrap();
        std::fs::write(root.join(package).join("Cargo.toml"), "").unwrap();
    }
    for tool in [Tool::Cli, Tool::Analyzer] {
        assert_eq!(
            tool.install_command(&root.join("crates/telar"), "1.2.3"),
            format!(
                "cargo install --path {}",
                root.join("crates/tools").join(tool.package()).display()
            )
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// An index of a later format may have lost any field but the ones that name it, and what wrote it is still what a reader has to say.
#[test]
fn an_index_of_an_unknown_shape_still_says_who_wrote_it() {
    let dir = scratch("shape");
    let path = dir.join("build.json");
    let index = |format: u32, telar_version: &str| {
        serde_json::json!({ "format": format, "producer": "tool 2.0.0", "telar_version": telar_version }).to_string()
    };
    let read = |text: String| {
        std::fs::write(&path, text).unwrap();
        read_current_index::<crate::BuildIndex>(&path, 7, "1.2.3").unwrap_err()
    };

    assert_eq!(
        read(index(8, "9.9.9")),
        Unusable::Format {
            found: 8,
            expected: 7,
            producer: "tool 2.0.0".to_string()
        }
    );
    assert_eq!(
        read(index(7, "9.9.9")),
        Unusable::TelarVersion {
            found: "9.9.9".to_string(),
            expected: "1.2.3".to_string(),
            producer: "tool 2.0.0".to_string()
        }
    );
    assert!(matches!(read(index(7, "1.2.3")), Unusable::Unreadable(_)));
    assert!(matches!(
        read("{ not json".to_string()),
        Unusable::Unreadable(_)
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_index_is_rewritten_for_what_it_says_and_never_for_who_says_it() {
    let dir = scratch("producer");
    let path = dir.join(".telar/build.json");
    let index = |producer: &str, uses_assets: bool| {
        serde_json::json!({ "producer": producer, "uses_assets": uses_assets }).to_string()
    };

    assert!(write_index(&path, &index("tool (a)", false)).unwrap());
    let first = std::fs::read_to_string(&path).unwrap();
    assert!(!write_index(&path, &index("tool (b)", false)).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);

    assert!(write_index(&path, &index("tool (b)", true)).unwrap());
    assert!(std::fs::read_to_string(&path).unwrap().contains("tool (b)"));

    std::fs::write(&path, "{ not json").unwrap();
    assert!(write_index(&path, &index("tool (b)", true)).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}
