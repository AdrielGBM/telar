//! What the root of `telar` exports, read from its source: a `cfg` hides from a build most of what another one exports.

use std::collections::BTreeSet;

use syn::{Item, UseTree, Visibility};

fn named(tree: &UseTree, names: &mut BTreeSet<String>) {
    match tree {
        UseTree::Path(path) => named(&path.tree, names),
        UseTree::Name(name) => {
            names.insert(name.ident.to_string());
        }
        UseTree::Rename(rename) => {
            names.insert(rename.rename.to_string());
        }
        UseTree::Group(group) => group.items.iter().for_each(|tree| named(tree, names)),
        UseTree::Glob(_) => panic!("a glob exports what nobody listed"),
    }
}

/// Every name the root exports in some build, `#[doc(hidden)]` ones left out.
pub(crate) fn root_exports() -> BTreeSet<String> {
    let file = syn::parse_file(include_str!("lib.rs")).expect("the crate root parses");
    let mut names = BTreeSet::new();
    for item in &file.items {
        let (attributes, visibility) = match item {
            Item::Use(item) => (&item.attrs, &item.vis),
            Item::Fn(item) => (&item.attrs, &item.vis),
            Item::Const(item) => (&item.attrs, &item.vis),
            Item::Mod(item) => (&item.attrs, &item.vis),
            _ => continue,
        };
        let hidden = attributes.iter().any(|attribute| {
            attribute.path().is_ident("doc")
                && attribute
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|argument| argument == "hidden")
        });
        if hidden || !matches!(visibility, Visibility::Public(_)) {
            continue;
        }
        match item {
            Item::Use(item) => named(&item.tree, &mut names),
            Item::Fn(item) => {
                names.insert(item.sig.ident.to_string());
            }
            Item::Const(item) => {
                names.insert(item.ident.to_string());
            }
            Item::Mod(item) => {
                names.insert(item.ident.to_string());
            }
            _ => {}
        }
    }
    names
}
