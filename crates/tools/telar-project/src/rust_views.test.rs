use super::*;
use std::fs;

/// The package `name`, whose `src` holds each of `files`.
fn package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rust_views_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (path, source) in files {
        let path = dir.join("src").join(path);
        fs::create_dir_all(path.parent().expect("a file in `src`")).expect("its directory");
        fs::write(path, source).expect("the file");
    }
    dir
}

fn found(
    name: &str,
    files: &[(&str, &str)],
    widgets: &[&str],
    logic: &[Logic],
) -> Vec<(String, usize)> {
    let dir = package(name, files);
    let views = ViewsSection {
        in_rust: RustViews::Warn,
        widgets: widgets.iter().map(ToString::to_string).collect(),
    };
    let found = rust_views(&dir, &views, logic)
        .into_iter()
        .map(|view| {
            let shown = crate::relative_slashed(&view.path, &dir);
            let shown = shown.unwrap_or_else(|| view.path.display().to_string());
            (shown, view.line)
        })
        .collect();
    let _ = fs::remove_dir_all(&dir);
    found
}

#[test]
fn a_view_built_in_rust_is_found_on_its_line() {
    let source = "use telar::{Container, Text};\n\nfn heading() {\n    let label = Text::new(said, style, look);\n    Container::column(vec![box_item(label)])\n}\n\nfn go() {\n    button(ButtonProps::props().label(\"Go\").build());\n    let held = telar::Children::one(move || held());\n    let rows = VirtualList::<Row>::new();\n}\n";
    let lines: Vec<usize> = found("built", &[("heading.rs", source)], &[], &[])
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    assert_eq!(lines, [4, 5, 9, 10, 11]);
}

#[test]
fn what_only_names_a_view_builds_none() {
    let source = "/// `Text::new(…)` draws a word.\nfn wide(item: &Text, of: Children, at: Overlay) -> &'static str {\n    let none = Children::default();\n    let kept = Movable::of(of);\n    let path = Path::new(\"src\");\n    let fits = Presence::EASE;\n    \"Text::new(said)\"\n}\n";
    assert_eq!(found("named", &[("wide.rs", source)], &[], &[]), []);
}

#[test]
fn tests_and_previews_build_what_they_like() {
    let root = "#[cfg(test)]\nmod support;\n\n#[cfg(test)]\nfn sample() {\n    Text::new(a, b, c);\n}\n\ntelar::__previews! {\n    mod previews;\n}\n\nfn drawn() {\n    Text::new(a, b, c);\n}\n";
    let built = "fn sample() {\n    Text::new(a, b, c);\n}\n";
    let files = [
        ("lib.rs", root),
        ("support.rs", built),
        ("previews/mod.rs", built),
        ("previews/sample.rs", built),
        ("lib.test.rs", built),
    ];
    assert_eq!(
        found("tests", &files, &[], &[]),
        [("src/lib.rs".to_string(), 14)]
    );
}

#[test]
fn a_module_listed_as_a_widgets_builds_what_it_likes_and_has_to_hold_one() {
    let widget = "impl LayoutItem for Mark {}\nfn mark() {\n    Text::new(a, b, c);\n}\n";
    let none = "fn mark() {\n    Text::new(a, b, c);\n}\n";
    let files = [("shared/marks.rs", widget), ("shared/mod.rs", "")];
    assert_eq!(found("widget", &files, &["shared::marks"], &[]), []);
    let files = [("shared/marks.rs", none)];
    assert_eq!(
        found("no_widget", &files, &["shared::marks", "gone"], &[]),
        [("telar.toml".to_string(), 1), ("telar.toml".to_string(), 1)]
    );
}

#[test]
fn the_logic_of_a_view_is_read_as_the_rest_of_the_package_is() {
    let logic = Logic {
        path: PathBuf::from("card.rsx"),
        first_line: 2,
        source: "let title = props.title;\nlet head = box_item(Text::new(a, b, c));\n".to_string(),
    };
    assert_eq!(
        found("logic", &[], &[], &[logic]),
        [("card.rsx".to_string(), 3)]
    );
}

/// The items a host or the kernel makes around a tree, which no view of a package is made of; `Path` shares its name with the standard library's, so naming it would flag every file path.
const NOT_OF_A_VIEW: &[&str] = &[
    "Box",
    "ClippedItem",
    "InContext",
    "MovableOutlet",
    "Path",
    "SurfaceFade",
    "SurfaceFrame",
    "SurfaceRoot",
    "SurfaceScaffold",
    "T",
    "Tools",
    "UnderHandles",
    "WindowRoot",
];

#[test]
fn every_item_a_view_is_made_of_is_one_the_check_knows() {
    let kernel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/ui-core/src");
    let mut items = BTreeSet::new();
    for path in collect_files_by_ext(&kernel, &["rs"], &|_| true) {
        if path.to_string_lossy().ends_with(".test.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("a file of the kernel");
        for named in rust_source::tokens(&source).windows(3) {
            if WIDGET_TRAITS.iter().any(|of| named[0].is_word(of))
                && named[1].is_word("for")
                && let Some(name) = named[2].ident()
            {
                items.insert(name.to_string());
            }
        }
    }
    let known: BTreeSet<String> = VIEW_ITEMS
        .iter()
        .chain(NOT_OF_A_VIEW)
        .map(ToString::to_string)
        .collect();
    assert_eq!(items, known);
}
