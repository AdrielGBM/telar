//! What `backend` and the root offer a platform outside this repository, held against what one has to name: the types of the traits it implements, and what the native platforms in this repository take from `platform_core`. Read from source, so that a `cfg` hides none of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use syn::UseTree;

use super::root_exports::{exports_of, named};

/// The platforms that run the app in a process of its own, and the accessibility bridge they share.
const NATIVE: [&str; 6] = [
    "accesskit",
    "android",
    "desktop",
    "headless",
    "tui",
    "winit",
];

/// What a native platform here takes that one outside has no use for, and why.
const INTERNAL: [(&str, &str); 0] = [];

fn sources_under(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("a source directory") {
        let path = entry.expect("an entry").path();
        let name = path.to_string_lossy();
        if path.is_dir() {
            sources_under(&path, found);
        } else if name.ends_with(".rs") && !name.ends_with(".test.rs") {
            found.push(path);
        }
    }
}

/// The path that starts at `text`, or the tree of them where it opens a group.
fn path_at(text: &str) -> &str {
    let mut depth = 0;
    let end = text.char_indices().find_map(|(at, character)| {
        match character {
            '{' if at == 0 || text[..at].ends_with("::") || depth > 0 => depth += 1,
            '}' if depth == 1 => return Some(at + 1),
            '}' if depth > 1 => depth -= 1,
            _ if depth > 0 || character.is_alphanumeric() || character == '_' => {}
            ':' if text[at..].starts_with("::") || text[..at].ends_with(':') => {}
            _ => return Some(at),
        }
        None
    });
    text[..end.unwrap_or(text.len())].trim_end_matches(':')
}

/// The item a path of `platform_core` names: what its modules hold, not a variant or a method of it.
fn item_of(path: &str) -> &str {
    path.split("::")
        .find(|step| !step.starts_with(char::is_lowercase))
        .unwrap_or_else(|| path.rsplit("::").next().expect("a path has a last step"))
}

fn taken_by(source: &str) -> BTreeSet<String> {
    let code = without_comments(source);
    let mut items = BTreeSet::new();
    for (at, crate_name) in code.match_indices("platform_core::") {
        let path = path_at(&code[at + crate_name.len()..]);
        let tree: UseTree = syn::parse_str(path).unwrap_or_else(|e| panic!("`{path}`: {e}"));
        let mut paths = BTreeMap::new();
        named(&tree, "", &mut paths);
        items.extend(paths.values().map(|path| item_of(path).to_owned()));
    }
    items
}

/// What the roots and `remote` export, by name: the root also brings some of `platform_core` in through the crates above it, under the same names.
fn offered() -> BTreeSet<String> {
    [
        include_str!("lib.rs"),
        include_str!("backend.rs"),
        include_str!("remote.rs"),
    ]
    .into_iter()
    .flat_map(|source| exports_of(source).into_keys())
    .collect()
}

fn without_comments(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .flat_map(|line| [line, "\n"])
        .collect()
}

#[test]
fn everything_the_traits_of_a_platform_name_can_be_named_outside() {
    let platform_core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../platform/platform-core/src");
    let read = |file| std::fs::read_to_string(platform_core.join(file)).expect("a source file");
    let known: BTreeSet<String> = exports_of(&read("lib.rs")).into_keys().collect();
    let code = without_comments(&read("window.rs"));
    let named: BTreeSet<String> = code
        .split("\npub trait ")
        .skip(1)
        .map(|rest| rest.split("\n}").next().expect("a split gives one part"))
        .flat_map(|body| body.split("fn ").skip(1))
        .filter_map(|function| function.split(['{', ';']).next())
        .flat_map(|signature| {
            signature.split(|character: char| !character.is_alphanumeric() && character != '_')
        })
        .filter(|name| name.starts_with(char::is_uppercase) && known.contains(*name))
        .map(str::to_owned)
        .collect();
    assert!(
        named.contains("SurfaceConsumedKeys"),
        "the signatures were read"
    );
    let missing: Vec<_> = named.difference(&offered()).cloned().collect();
    assert!(missing.is_empty(), "named and not offered: {missing:?}");
}

#[test]
fn a_platform_outside_can_take_everything_the_native_ones_here_do() {
    let offered = offered();
    let platforms = Path::new(env!("CARGO_MANIFEST_DIR")).join("../platform");
    let mut taken = BTreeSet::new();
    for platform in NATIVE {
        let mut sources = Vec::new();
        sources_under(
            &platforms.join(format!("platform-{platform}/src")),
            &mut sources,
        );
        for source in sources {
            taken.extend(taken_by(
                &std::fs::read_to_string(source).expect("a source file"),
            ));
        }
    }
    let internal: BTreeSet<String> = INTERNAL.map(|(name, _)| name.to_owned()).into();
    let missing: Vec<_> = taken
        .iter()
        .filter(|name| !offered.contains(*name) && !internal.contains(*name))
        .collect();
    let stale: Vec<_> = internal
        .iter()
        .filter(|name| offered.contains(*name) || !taken.contains(*name))
        .collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "taken by a native platform and not offered: {missing:?}\nlisted as internal and offered, or not taken: {stale:?}"
    );
}

#[test]
fn every_way_to_name_an_item_is_read() {
    let taken = taken_by(
        "use platform_core::{Event, accessibility::{Role, transcript}};\n\
         // platform_core::Ignored\n\
         fn key() -> platform_core::Key { platform_core::Key::Named(platform_core::NamedKey::Tab) }\n\
         let wake = platform_core::window_waker(&window);\n\
         let extent = platform_core::ime::Ime::Commit { text };",
    );
    let expected = [
        "Event",
        "Ime",
        "Key",
        "NamedKey",
        "Role",
        "transcript",
        "window_waker",
    ];
    assert_eq!(taken, expected.map(str::to_owned).into());
}
