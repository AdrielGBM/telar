//! The checks past parsing: undefined style classes and i18n keys the catalog does not define.

use std::collections::HashSet;

use telar_parser::{Element, RsxDocument, ViewNode};

use crate::{Diagnostic, Span};

/// A filesystem-free view of the project's baked i18n catalog, used to validate `t"key"` markup against the keys the catalog actually defines. The keys come from the caller, so this crate never touches disk.
pub struct CatalogView<'a> {
    /// The i18n keys the catalog defines.
    pub keys: &'a HashSet<String>,
}

impl<'a> CatalogView<'a> {
    /// `None` when `keys` is empty: a project that never opted into i18n gets no key diagnostics rather than one per `t"…"`.
    pub fn of(keys: &'a HashSet<String>) -> Option<Self> {
        (!keys.is_empty()).then_some(Self { keys })
    }
}

/// Everything the per-node checks read, gathered once. Passed by reference through the walk so adding a check does not mean threading another positional argument through every recursion site.
struct Ctx<'a> {
    defined_classes: HashSet<&'a str>,
    catalog: Option<&'a CatalogView<'a>>,
}

/// Runs the `.rsx` semantic checks (undefined style classes, unknown i18n keys) over a parsed document, returning neutral diagnostics. `catalog` is `None` when the project has no translations; `imported` names the classes the document's `[style]` imports resolved to, which a view may name as its own.
///
/// A *value* is not checked here at all: it is a Rust expression, and rustc judges it against the `.rsx` line the source map points at. The checks that remain are the ones about the markup's own vocabulary — a class nobody declared, an i18n key the catalog does not hold.
pub fn semantic_diagnostics<'a>(
    doc: &'a RsxDocument,
    catalog: Option<&'a CatalogView<'a>>,
    imported: &[&'a str],
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let ctx = Ctx {
        defined_classes: doc
            .style
            .classes
            .iter()
            .map(|c| c.name.as_str())
            .chain(imported.iter().copied())
            .collect(),
        catalog,
    };

    for nodes in doc.views() {
        check_nodes(nodes, &ctx, &mut diagnostics);
    }

    diagnostics
}

fn check_nodes(nodes: &[ViewNode], ctx: &Ctx, diagnostics: &mut Vec<Diagnostic>) {
    for node in nodes {
        match node {
            ViewNode::Element(el) => check_element(el, ctx, diagnostics),
            ViewNode::IfBlock(b) => {
                check_nodes(&b.then_branch, ctx, diagnostics);
                if let Some(else_b) = &b.else_branch {
                    check_nodes(else_b, ctx, diagnostics);
                }
            }
            ViewNode::ForBlock(b) => check_nodes(&b.body, ctx, diagnostics),
            ViewNode::MatchBlock(b) => {
                for arm in &b.arms {
                    check_nodes(&arm.body, ctx, diagnostics);
                }
            }
            ViewNode::Placement(placement) => check_nodes(&placement.body, ctx, diagnostics),
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => {}
        }
    }
}

fn check_element(el: &Element, ctx: &Ctx, diagnostics: &mut Vec<Diagnostic>) {
    let span = Span::line(el.line);

    for class in &el.classes {
        if !ctx.defined_classes.contains(class.as_str()) {
            diagnostics.push(Diagnostic::warning(
                format!("Style class `@{class}` is not defined in [style] nor imported there"),
                span.clone(),
            ));
        }
    }

    check_i18n_keys(el, ctx, &span, diagnostics);

    check_nodes(&el.children, ctx, diagnostics);
}

/// Flags a `t"key"` — as element content (`text t"nav.title"`) or as an attribute value (`btn label:t"buttons.save"`) — whose key the catalog does not define.
///
/// Worth catching here specifically: unlike the `t!` macro, which validates its key at compile time, a markup key that misses falls back to rendering the key string itself. So the only symptom is `nav.titel` showing up in the UI, with nothing failing anywhere.
fn check_i18n_keys(el: &Element, ctx: &Ctx, span: &Span, diagnostics: &mut Vec<Diagnostic>) {
    let Some(catalog) = ctx.catalog else {
        return;
    };
    let mut check = |key: &str, where_: &str| {
        let key = key.trim();
        if key.is_empty() || catalog.keys.contains(key) {
            return;
        }
        diagnostics.push(Diagnostic::warning(
            format!(
                "Unknown translation key `{key}` in {where_} — not defined in any locale catalog"
            ),
            span.clone(),
        ));
    };
    if el.content_i18n
        && let Some(content) = el.content.as_deref()
    {
        check(content, "t\"…\"");
    }
    // An attribute's catalog lookup is `t!("…")` now, and the macro validates its own key.
}

#[cfg(test)]
#[path = "semantic.test.rs"]
mod tests;
