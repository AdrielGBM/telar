//! The checks past parsing: undefined style classes, captures a closure takes without its sigil, and i18n keys the catalog does not define.

use std::collections::HashSet;

use telar_parser::{Element, LogicZone, RsxDocument, ViewNode};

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

/// Runs the `.rsx` semantic checks (undefined style classes, unquoted captures, unknown i18n keys) over a parsed document, returning neutral diagnostics. `catalog` is `None` when the project has no translations; `imported` names the classes the document's `[style]` imports resolved to, which a view may name as its own.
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
    diagnostics.extend(unsigiled_captures(doc));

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

/// Bindings a `[logic]` zone constructs from something that is certainly not `Copy`, with the 1-based `.rsx` line each was bound on.
///
/// Certainly, not probably: only shapes whose type is knowable from the text alone. Nothing here has type information, so a guess would warn about an `i32` a closure captures perfectly well, and a warning that fires on correct code is worse than none.
fn non_copy_bindings(logic: &LogicZone) -> Vec<(String, usize)> {
    const CONSTRUCTORS: [&str; 8] = [
        "Rc::new(",
        "Arc::new(",
        "String::from(",
        "Vec::new(",
        "vec![",
        "HashMap::new(",
        "BTreeMap::new(",
        ".to_string()",
    ];
    let mut depth = 0usize;
    logic
        .source
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let outermost = depth == 0;
            depth = depth_after(line, depth);
            if !outermost {
                return None;
            }
            let rest = line.trim().strip_prefix("let ")?;
            if !CONSTRUCTORS.iter().any(|c| rest.contains(c)) {
                return None;
            }
            let name = rest
                .split(['=', ':'])
                .next()?
                .trim()
                .trim_start_matches("mut ")
                .trim();
            is_plain_ident(name).then(|| (name.to_string(), logic.start_line + index))
        })
        .collect()
}

/// How deep in braces the logic is after `line`, starting `depth` deep: a `let` the view can capture is one written at the outermost level, not one inside a `fn`, an `impl` or a block, which no closure of the view sees.
fn depth_after(line: &str, depth: usize) -> usize {
    let quoted = string_spans(line);
    line.char_indices()
        .filter(|(at, _)| !quoted.iter().any(|span| span.contains(at)))
        .fold(depth, |depth, (_, ch)| match ch {
            '{' => depth + 1,
            '}' => depth.saturating_sub(1),
            _ => depth,
        })
}

fn is_plain_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !s.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// Every closure body the view contains, as raw text. Enough to ask which of them name a binding, which is all this check needs and all it can get without types.
fn closure_bodies(nodes: &[ViewNode], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            ViewNode::Element(el) => {
                for attr in &el.attributes {
                    let text = attr.value.text();
                    if attr.key.starts_with("on_") || text.contains("||") {
                        out.push(text.to_string());
                    }
                }
                closure_bodies(&el.children, out);
            }
            ViewNode::ForBlock(block) => closure_bodies(&block.body, out),
            ViewNode::IfBlock(block) => {
                closure_bodies(&block.then_branch, out);
                if let Some(other) = &block.else_branch {
                    closure_bodies(other, out);
                }
            }
            ViewNode::MatchBlock(block) => {
                for arm in &block.arms {
                    closure_bodies(&arm.body, out);
                }
            }
            _ => {}
        }
    }
}

/// Warns when a binding that cannot be `Copy` is captured, without its sigil, by more than one closure.
///
/// The second closure to capture it finds it moved. rustc says so eventually and says it well — the terminal maps the error onto this line — but it says it after a compile, and its advice is to clone, which is the bookkeeping the sigil exists to remove. `$name` is the answer, and this is early enough to be the first place the author reads it.
fn unsigiled_captures(doc: &RsxDocument) -> Vec<Diagnostic> {
    let mut bodies = Vec::new();
    for nodes in doc.views() {
        closure_bodies(nodes, &mut bodies);
    }
    non_copy_bindings(&doc.logic)
        .into_iter()
        .filter(|(name, _)| {
            let sigiled = format!("${name}");
            bodies
                .iter()
                .filter(|body| mentions(body, name) && !body.contains(&sigiled))
                .count()
                > 1
        })
        .map(|(name, line)| {
            Diagnostic::warning(
                format!(
                    "`{name}` is captured by more than one closure without its sigil; write `${name}` so each gets its own copy"
                ),
                Span::line(line),
            )
        })
        .collect()
}

/// Whether `body` names `binding` as a whole word and as code, so `held` does not match `withheld` and a translation key does not match the binding it happens to spell — `t!("settings.save.network")` is not a capture of `save`.
fn mentions(body: &str, binding: &str) -> bool {
    let quoted = string_spans(body);
    body.match_indices(binding).any(|(at, _)| {
        let before = body[..at].chars().next_back();
        let after = body[at + binding.len()..].chars().next();
        let boundary = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        boundary(before) && boundary(after) && !quoted.iter().any(|span| span.contains(&at))
    })
}

/// The byte ranges the double-quoted string literals in `body` occupy. Escapes are honored; a raw string's `r#"…"#` hashes are not, which can only end a span early and cost a warning nobody was owed.
fn string_spans(body: &str) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();
    let mut chars = body.char_indices();
    while let Some((at, ch)) = chars.next() {
        if ch != '"' {
            continue;
        }
        let start = at + 1;
        let mut escaped = false;
        for (end, ch) in chars.by_ref() {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                spans.push(start..end);
                break;
            }
        }
    }
    spans
}

#[cfg(test)]
#[path = "semantic.test.rs"]
mod tests;
