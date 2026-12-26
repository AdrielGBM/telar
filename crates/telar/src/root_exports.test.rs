//! What the root of a crate exports, read from its source: a `cfg` hides from a build most of what another one exports.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use syn::{Attribute, Ident, Item, UseTree, Visibility};

/// Every name `tree` brings in, with the path it is reached by.
pub(crate) fn named(tree: &UseTree, path: &str, names: &mut BTreeMap<String, String>) {
    let under = |ident: &Ident| format!("{path}{ident}");
    match tree {
        UseTree::Path(step) => named(&step.tree, &format!("{}::", under(&step.ident)), names),
        UseTree::Name(name) => {
            names.insert(name.ident.to_string(), under(&name.ident));
        }
        UseTree::Rename(rename) => {
            names.insert(rename.rename.to_string(), under(&rename.ident));
        }
        UseTree::Group(group) => group.items.iter().for_each(|tree| named(tree, path, names)),
        UseTree::Glob(_) => panic!("a glob exports what nobody listed"),
    }
}

fn is_hidden(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("doc")
            && attribute
                .parse_args::<Ident>()
                .is_ok_and(|argument| argument == "hidden")
    })
}

/// Every name the root in `source` exports in some build with the path behind it, `#[doc(hidden)]` ones left out.
pub(crate) fn exports_of(source: &str) -> BTreeMap<String, String> {
    let file = syn::parse_file(source).expect("the crate root parses");
    let mut names = BTreeMap::new();
    for item in &file.items {
        let (attributes, visibility, ident) = match item {
            Item::Use(item) => (&item.attrs, &item.vis, None),
            Item::Fn(item) => (&item.attrs, &item.vis, Some(&item.sig.ident)),
            Item::Const(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            Item::Static(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            Item::Mod(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            Item::Struct(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            Item::Enum(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            Item::Trait(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            Item::Type(item) => (&item.attrs, &item.vis, Some(&item.ident)),
            _ => continue,
        };
        if is_hidden(attributes) || !matches!(visibility, Visibility::Public(_)) {
            continue;
        }
        match (item, ident) {
            (Item::Use(item), _) => named(&item.tree, "", &mut names),
            (_, Some(ident)) => {
                names.insert(ident.to_string(), ident.to_string());
            }
            _ => {}
        }
    }
    names
}

/// Every name the root of `telar` exports in some build.
pub(crate) fn root_exports() -> BTreeSet<String> {
    exports_of(include_str!("lib.rs")).into_keys().collect()
}

/// A name added to the root is read as a line of this list's diff: what an application or a component writes, generated code's plumbing being in `__markup` and a runner's half in `backend`.
#[test]
fn the_root_exports_what_is_listed() {
    let listed: Vec<&str> = include_str!("../fixtures/root_exports.txt")
        .lines()
        .collect();
    assert!(listed.is_sorted(), "the list is kept sorted");
    let listed: BTreeSet<String> = listed.into_iter().map(str::to_owned).collect();
    let exported = root_exports();
    let unlisted: Vec<_> = exported.difference(&listed).collect();
    let missing: Vec<_> = listed.difference(&exported).collect();
    assert!(
        unlisted.is_empty() && missing.is_empty(),
        "exported and not listed: {unlisted:?}\nlisted and not exported: {missing:?}"
    );
}

/// Generated code imports the root and each plugin whole, so a name both have for two things is ambiguous where it is written.
#[test]
fn no_first_party_crate_gives_a_name_of_the_root_another_meaning() {
    let root = root_exports();
    let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut shared = BTreeSet::new();
    for plugin in std::fs::read_dir(plugins).expect("the plugins") {
        let plugin = plugin.expect("a plugin");
        let source =
            std::fs::read_to_string(plugin.path().join("src/lib.rs")).expect("a plugin's root");
        for (name, path) in exports_of(&source) {
            if root.contains(&name) && !path.starts_with("telar::") {
                shared.insert(format!("{}: {path}", plugin.file_name().display()));
            }
        }
    }
    assert!(shared.is_empty(), "{shared:#?}");
}
