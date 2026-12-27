use std::collections::BTreeSet;
use std::path::Path;

use syn::{FnArg, ImplItem, Item, ReturnType, Type, Visibility};

use super::*;

/// The builders a tag's keys are read off, each with the key it is written as where the two names differ.
const SPELLED: &[(&str, &str)] = &[
    ("absolute_fill", "absolute"),
    ("described_role", "role"),
    ("display_grid", "cols"),
    ("display_none", "shown"),
    ("flex_axis", "axis"),
    ("flex_column", "axis"),
    ("flex_row", "axis"),
    ("flex_row_reverse", "axis"),
    ("positioned_by", "positioned"),
    ("presented", "reached_by"),
    ("principal_surface", "surface"),
    ("snap", "snap_x"),
    ("sticky_when", "sticky"),
    ("stop", "role"),
    ("stop_label", "a11y_label"),
    ("transform", "rotate"),
    ("col_tracks", "cols"),
];

/// The builders no key writes, each with why a view has no use for one.
const FROM_RUST_ONLY: &[(&str, &str)] = &[
    (
        "align_self_stretch_unless_set",
        "what a leaf takes by default, under any `align_self:` written on it",
    ),
    (
        "auto_cols",
        "sizes the tracks past those a `cols:` names, which a grid placed in order never makes",
    ),
    (
        "auto_rows",
        "a row of a grid placed in order is as tall as what stands in it, which says its own `height:`",
    ),
    (
        "bordered",
        "added for a box with a `stroke:`, whose frame needs the cell",
    ),
    (
        "centers_in_its_height",
        "how a text says it draws, which the `text` tag says itself",
    ),
    (
        "col_at",
        "a grid places its boxes in the order they are written, so a box moves by moving its line",
    ),
    (
        "declaring",
        "the text keys written on the box itself, `font_size:` and the rest",
    ),
    (
        "drag_source",
        "takes two closures as one drag out of the window, which `[logic]` has no box to hand to",
    ),
    (
        "drop_target",
        "takes a target and two closures as one place to drop from outside the window",
    ),
    (
        "justify_items",
        "a grid's box places itself in its column with an `align:` of what it holds",
    ),
    (
        "margin",
        "the four sides at once, which `margin_top:` and the rest name one by one",
    ),
    (
        "margin_left",
        "a place worked out in the surface's own coordinates, which `anchored:` sets",
    ),
    (
        "max_size_within",
        "the rooms an anchored box has, which `anchored:` caps it to",
    ),
    (
        "on_press_away",
        "what a backdrop is put away by, which an `overlay` hears itself with `press_away:` and `on_dismiss:`",
    ),
    (
        "pad_left",
        "a side of the screen, where a view names the side the text starts from",
    ),
    (
        "pad_right",
        "a side of the screen, where a view names the side the text starts from",
    ),
    (
        "row_at",
        "a grid places its boxes in the order they are written, so a box moves by moving its line",
    ),
    (
        "row_tracks",
        "a row of a grid placed in order is as tall as what stands in it, which says its own `height:`",
    ),
    (
        "styled_by",
        "what a layout key reading state already follows",
    ),
];

/// The builders `ty` has in `files`: the methods its own `impl` blocks make public that take the value and hand it back, a `maybe_` one being the builder it stands beside.
fn builders(ty: &str, files: &[&str]) -> BTreeSet<String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = BTreeSet::new();
    for file in files {
        let path = crates.join(file);
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for item in syn::parse_file(&source)
            .expect("a file that compiles")
            .items
        {
            let Item::Impl(block) = item else { continue };
            let of_ty = matches!(&*block.self_ty, Type::Path(path) if path.path.is_ident(ty));
            if block.trait_.is_some() || !of_ty {
                continue;
            }
            for method in block.items {
                let ImplItem::Fn(method) = method else {
                    continue;
                };
                let takes_itself = matches!(method.sig.inputs.first(), Some(FnArg::Receiver(receiver)) if matches!(receiver.kind, syn::ReceiverKind::Value));
                let hands_back =
                    matches!(&method.sig.output, ReturnType::Type(_, ty) if returns_self(ty));
                if matches!(method.vis, Visibility::Public(_)) && takes_itself && hands_back {
                    let name = method.sig.ident.to_string();
                    found.insert(name.strip_prefix("maybe_").unwrap_or(&name).to_string());
                }
            }
        }
    }
    assert!(!found.is_empty(), "`{ty}` has builders");
    found
}

/// Whether `ty` is `Self`, or a `Result` of it.
fn returns_self(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    let Some(last) = path.path.segments.last() else {
        return false;
    };
    last.ident == "Self"
        || matches!(&last.arguments, syn::PathArguments::AngleBracketed(of) if of.args.iter().any(|arg| matches!(arg, syn::GenericArgument::Type(ty) if returns_self(ty))))
}

/// A box, a scroll and a layout style as Rust builds them, each with the tags that write one.
fn built() -> [(&'static str, BTreeSet<String>, BTreeSet<&'static str>); 3] {
    let keys = |tags: &[&str]| tags.iter().flat_map(|tag| tag_attr_keys(tag)).collect();
    [
        (
            "StyledContainer",
            builders(
                "StyledContainer",
                &[
                    "ui/ui-core/src/styled_container.rs",
                    "ui/ui-core/src/item_cursor.rs",
                ],
            ),
            keys(&["box"]),
        ),
        (
            "LayoutScrollArea",
            builders("LayoutScrollArea", &["ui/ui-core/src/scroll_area.rs"]),
            keys(&["scroll"]),
        ),
        (
            "LayoutStyle",
            builders(
                "LayoutStyle",
                &[
                    "layout/layout-core/src/style.rs",
                    "layout/layout-core/src/css.rs",
                ],
            ),
            keys(&["box", "grid"]),
        ),
    ]
}

#[test]
fn everything_rust_builds_a_box_a_scroll_or_a_style_with_is_a_key_or_says_why_it_is_not() {
    let mut unsaid = Vec::new();
    for (ty, builders, keys) in built() {
        for builder in builders {
            let spelled = SPELLED
                .iter()
                .find(|(name, _)| *name == builder)
                .map_or(builder.as_str(), |(_, key)| key);
            let from_rust_only = FROM_RUST_ONLY.iter().any(|(name, _)| *name == builder);
            let has_key = keys.contains(spelled) || keys.contains(builder.as_str());
            match (has_key, from_rust_only) {
                (false, false) => unsaid.push(format!("`{ty}::{builder}` has no key")),
                (true, true) => unsaid.push(format!("`{ty}::{builder}` is written `{spelled}:`")),
                _ => {}
            }
        }
    }
    assert!(unsaid.is_empty(), "{unsaid:#?}");
}

#[test]
fn every_builder_said_to_have_no_key_or_another_name_is_still_there() {
    let builders: BTreeSet<String> = built()
        .into_iter()
        .flat_map(|(_, builders, _)| builders)
        .collect();
    let named = SPELLED.iter().chain(FROM_RUST_ONLY).map(|(name, _)| *name);
    let gone: Vec<&str> = named.filter(|name| !builders.contains(*name)).collect();
    assert!(gone.is_empty(), "{gone:?}");
}
