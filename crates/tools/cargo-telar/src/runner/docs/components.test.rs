use std::path::Path;

use telar_project::FormerTag;

use super::{
    ComponentDoc, Found, PartDoc, Reader, SlotDoc, components_of, components_of_workspace,
    read_package,
};

const CARD: &str = r#"
[logic]
/// A card around what it holds.
pub struct Props {
    /// What it is called.
    #[props(into)]
    pub title: Reactive<String>,
    /// How wide it is.
    pub width_kept: f32 = 240.0,
    #[props(default, excludes(quiet))]
    pub loud: bool,
    #[props(default)]
    pub quiet: bool,
    /// Its body.
    pub children: Children,
    /// Drawn over the body.
    pub header: Children,
    /// One row for each layer.
    pub row: Template<Layer>,
    /// The strip under the body.
    #[props(some, default)]
    pub footer_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

[view]
box
    children props.children
"#;

fn package(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a file is in a directory"))
            .expect("the directory is made");
        std::fs::write(path, text).expect("the file is written");
    }
    dir
}

fn exported(dir: &Path) -> Vec<String> {
    let mut found = Found::default();
    read_package(dir, Reader::Dependent("kit"), &mut found);
    paths(found)
}

fn paths(found: Found) -> Vec<String> {
    assert_eq!(found.problems, Vec::<String>::new());
    found
        .components
        .into_iter()
        .map(|component| component.path)
        .collect()
}

fn only(found: Found) -> ComponentDoc {
    assert_eq!(found.problems, Vec::<String>::new());
    let [component] = <[ComponentDoc; 1]>::try_from(found.components).expect("one component");
    component
}

#[test]
fn a_component_tells_its_props_its_children_and_its_parts_apart() {
    let dir = package(&[("src/cards/card.rsx", CARD)]);
    let card = only(components_of(dir.path()));
    assert_eq!(card.name, "card");
    assert_eq!(card.path, "crate::cards::card::card");
    assert_eq!(card.doc, "A card around what it holds.");
    let props: Vec<(&str, &str, bool, Option<&str>)> = card
        .props
        .iter()
        .map(|prop| {
            (
                prop.name.as_str(),
                prop.takes.as_str(),
                prop.required,
                prop.default.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        props,
        [
            ("title", "Reactive<String>", true, None),
            ("width_kept", "f32", false, Some("240.0")),
            ("loud", "bool", false, None),
            ("quiet", "bool", false, None),
        ]
    );
    assert_eq!(card.props[0].doc, "What it is called.");
    assert_eq!(card.props[2].excludes, ["quiet"]);
    assert_eq!(
        card.slots,
        [
            SlotDoc {
                slot: None,
                with: None,
                doc: "Its body.".into(),
            },
            SlotDoc {
                slot: Some("header".into()),
                with: None,
                doc: "Drawn over the body.".into(),
            },
            SlotDoc {
                slot: Some("row".into()),
                with: Some("Layer".into()),
                doc: "One row for each layer.".into(),
            },
        ]
    );
    assert_eq!(
        card.parts,
        [PartDoc {
            name: "footer".into(),
            doc: "The strip under the body.".into(),
        }]
    );
}

#[test]
fn a_component_written_in_rust_is_described_as_one_in_markup_is() {
    let props = "use telar::prelude::*;\n/// Draws a gauge.\n#[derive(Props)]\n#[props(layer)]\npub struct GaugeProps { pub level: f32 }\npub fn gauge(props: GaugeProps) -> Built { todo!() }\n";
    let dir = package(&[("src/gauge.rs", props)]);
    let gauge = only(components_of(dir.path()));
    assert_eq!((gauge.name.as_str(), gauge.layer), ("gauge", true));
    assert_eq!(gauge.doc, "Draws a gauge.");
    assert_eq!(gauge.props[0].name, "level");

    let arguments = "/// Draws a dial.\n#[telar::component]\npub fn dial(#[props(default = 2)] marks: u32) -> Built { todo!() }\n";
    let dir = package(&[("src/dial.rs", arguments)]);
    let dial = only(components_of(dir.path()));
    assert_eq!(dial.doc, "Draws a dial.");
    assert_eq!(dial.props[0].default.as_deref(), Some("2"));
}

#[test]
fn a_function_that_is_no_component_and_a_test_are_left_out() {
    let dir = package(&[
        ("src/lib.rs", "pub fn area(size: Size) -> f32 { 0.0 }\n"),
        (
            "src/card.test.rs",
            "#[component]\npub fn probe() -> Built { todo!() }\n",
        ),
    ]);
    assert_eq!(components_of(dir.path()).components, []);
}

#[test]
fn a_crate_the_project_depends_on_gives_what_its_root_exports() {
    let empty = "[view]\nbox\n";
    let dir = package(&[
        ("telar.toml", "[telar]\nlibrary = true\n"),
        (
            "src/lib.rs",
            "pub mod open;\npub use inner::{shelf::shelf, whole::*};\nmod inner;\n",
        ),
        ("src/open/tray.rsx", empty),
        ("src/inner/shelf.rsx", empty),
        ("src/inner/hidden.rsx", empty),
        ("src/inner/whole/crate_box.rsx", empty),
    ]);
    assert_eq!(
        exported(dir.path()),
        ["kit::crate_box", "kit::shelf", "kit::tray"]
    );
}

#[test]
fn a_file_that_does_not_parse_is_named_and_the_others_are_described() {
    let dir = package(&[
        ("src/broken.rsx", "[view]\n    box fill:\n  text\n"),
        ("src/whole.rsx", "[view]\nbox\n"),
    ]);
    let found = components_of(dir.path());
    assert_eq!(found.components.len(), 1);
    assert_eq!(found.problems.len(), 1);
    assert!(
        found.problems[0].contains("broken.rsx"),
        "{found:?}",
        found = found.problems
    );
}

#[test]
fn a_doc_names_what_it_links_to_in_its_own_crate_and_keeps_a_link_to_a_page() {
    let source = r#"
[logic]
/// Goes under a [`card`](crate::card), as [`Self::title`] says; see [`the guide`](https://example.com/cards).
pub struct Props {
    /// Read by a [`card`].
    pub title: String,
}

[view]
box
"#;
    let dir = package(&[("src/note.rsx", source)]);
    let note = only(components_of(dir.path()));
    assert_eq!(
        note.doc,
        "Goes under a `card`, as `title` says; see [`the guide`](https://example.com/cards)."
    );
    assert_eq!(note.props[0].doc, "Read by a `card`.");
}

const WORKSPACE: &str = "[workspace]\nmembers = [\"apps/*\", \"kit\"]\n";
const DESK: &str = "[package]\nname = \"desk-app\"\n";
const PHONE: &str = "[package]\nname = \"phone\"\n";
const KIT: &str = "[package]\nname = \"kit\"\n";
const TAKES_KIT: &str = "[telar]\nprelude = [\"kit\"]\n";

#[test]
fn a_workspace_tells_each_component_once_by_the_package_it_is_in() {
    let view = "[view]\nbox\n";
    let dir = package(&[
        ("Cargo.toml", WORKSPACE),
        ("apps/desk/Cargo.toml", DESK),
        ("apps/desk/telar.toml", TAKES_KIT),
        ("apps/desk/src/card.rsx", view),
        ("apps/phone/Cargo.toml", PHONE),
        ("apps/phone/telar.toml", TAKES_KIT),
        ("apps/phone/src/card.rsx", view),
        ("kit/Cargo.toml", KIT),
        (
            "kit/src/lib.rs",
            "pub use shelf::shelf;\nmod shelf;\nmod inner;\n",
        ),
        ("kit/src/shelf.rsx", view),
        ("kit/src/inner.rsx", view),
        ("kit/src/inner/shelf.rsx", view),
    ]);
    let mut told = paths(components_of_workspace(dir.path()));
    told.sort();
    assert_eq!(
        told,
        [
            "desk_app::card::card",
            "kit::inner::inner",
            "kit::inner::shelf::shelf",
            "kit::shelf::shelf",
            "phone::card::card"
        ]
    );
}

#[test]
fn a_member_that_writes_no_markup_is_described_only_by_what_it_exports_to_one_that_does() {
    let gauge = "pub struct Level;\n/// Draws a gauge.\n#[component]\npub fn gauge(level: f32) -> Built { todo!() }\n#[component]\nfn needle() -> Built { todo!() }\n";
    let dir = package(&[
        ("Cargo.toml", WORKSPACE),
        (
            "apps/desk/Cargo.toml",
            "[package]\nname = \"desk-app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nkit = { path = \"../../kit\" }\n",
        ),
        ("apps/desk/telar.toml", TAKES_KIT),
        ("apps/desk/src/lib.rs", ""),
        ("apps/desk/src/card.rsx", "[view]\nbox\n"),
        (
            "kit/Cargo.toml",
            "[package]\nname = \"kit\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("kit/src/lib.rs", gauge),
    ]);
    assert_eq!(
        paths(components_of_workspace(dir.path())),
        ["desk_app::card::card", "kit::gauge"]
    );
}

#[test]
fn a_former_tag_of_the_component_crate_is_none_of_its_components_and_its_replacement_is_one() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/telar-components");
    let mut found = Found::default();
    read_package(&dir, Reader::Dependent("telar_components"), &mut found);
    let component = |tag: &str| found.components.iter().find(|it| it.name == tag);
    let manifest = telar_project::TelarManifest::load(&dir).expect("its telar.toml loads");
    assert!(!manifest.telar.former_tags.is_empty());
    for (tag, former) in &manifest.telar.former_tags {
        assert!(component(tag).is_none(), "`{tag}` is a component");
        let FormerTag::Written(call) = former else {
            continue;
        };
        let mut words = call.split_whitespace();
        let written = words
            .next()
            .and_then(component)
            .unwrap_or_else(|| panic!("`{tag}`: `{call}` calls no component"));
        for word in words {
            let key = word.split_once(':').map_or(word, |(key, _)| key);
            assert!(
                written.props.iter().any(|prop| prop.name == key),
                "`{tag}`: `{}` has no `{key}`",
                written.name
            );
        }
    }
}
