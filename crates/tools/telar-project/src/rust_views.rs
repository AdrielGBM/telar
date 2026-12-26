use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::collect_files_by_ext;
use crate::rust_source::{self, Token};

/// What a place where a package's Rust builds a view does to `cargo telar check`.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RustViews {
    /// Nothing: a view may be written in either.
    #[default]
    Allow,
    /// Say where it is and carry on.
    Warn,
    /// Say where it is and fail.
    Fail,
}

/// The `[telar.views]` table: whether a package keeps its views in `.rsx`, and which of its modules hold a widget written by hand.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ViewsSection {
    /// What a view built in Rust does, [`RustViews::Allow`] when unset.
    #[serde(default)]
    pub in_rust: RustViews,
    /// The modules that hold a widget written by hand, which build what they like: `"shared::marks"` for `src/shared/marks.rs`. Each has to hold one.
    #[serde(default)]
    pub widgets: Vec<String>,
}

/// The logic of one `.rsx`, as Rust.
#[derive(Debug, Clone)]
pub struct Logic {
    /// The `.rsx` it stands in.
    pub path: PathBuf,
    /// The 1-based line of the file its source starts on.
    pub first_line: usize,
    /// What it says.
    pub source: String,
}

/// One place where a package builds a view in Rust, or one module it lists as a widget's that holds none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustView {
    /// The file it is in.
    pub path: PathBuf,
    /// Its 1-based line there.
    pub line: usize,
    /// What is wrong there, and what to write.
    pub message: String,
}

/// The items a view is made of, each under the name its constructors are called on.
const VIEW_ITEMS: &[&str] = &[
    "Bitmap",
    "Canvas",
    "Container",
    "ErrorBoundary",
    "FixedLayer",
    "Image",
    "Input",
    "LayoutScrollArea",
    "LayoutTransition",
    "Lazy",
    "Mask",
    "Overlay",
    "Presence",
    "ReactiveList",
    "Rectangle",
    "Region",
    "ScopeProvider",
    "ScrollArea",
    "ScrollPage",
    "StyledContainer",
    "Svg",
    "Text",
    "VirtualList",
];

/// What wraps a subtree built in Rust, each with the calls that take one it has not been handed.
const WRAPPERS: &[(&str, &[&str])] = &[
    ("Children", &["new", "one"]),
    ("Template", &["new", "one"]),
    ("Movable", &["new"]),
];

/// The traits a widget written by hand implements one of.
const WIDGET_TRAITS: [&str; 2] = ["LayoutItem", "Component"];

/// Where the Rust of the package at `package_dir` builds a view: a layout item, a component's props, or a `Children` around either, in the `logic` of its `.rsx` files and in its `.rs` ones. Tests and previews build what they like, and so does each module `views` lists as a widget's, which is told when it holds none.
pub fn rust_views(package_dir: &Path, views: &ViewsSection, logic: &[Logic]) -> Vec<RustView> {
    let src = package_dir.join("src");
    let files: Vec<(PathBuf, Vec<Token>)> =
        collect_files_by_ext(&src, &["rs"], &|name| !name.starts_with('.'))
            .into_iter()
            .filter(|path| !path.to_string_lossy().ends_with(".test.rs"))
            .filter_map(|path| {
                let source = std::fs::read_to_string(&path).ok()?;
                Some((path, rust_source::tokens(&source)))
            })
            .collect();
    let exempt: Vec<PathBuf> = files
        .iter()
        .flat_map(|(path, tokens)| exempt_modules(path, tokens))
        .collect();
    let mut found = Vec::new();
    let mut widgets = BTreeSet::new();
    for (path, tokens) in &files {
        let module = module_name(&src, path);
        if views.widgets.contains(&module) {
            if holds_a_widget(tokens) {
                widgets.insert(module);
            }
            continue;
        }
        if exempt
            .iter()
            .any(|root| path.starts_with(root) || *path == root.with_extension("rs"))
        {
            continue;
        }
        found.extend(
            built_in(tokens)
                .into_iter()
                .map(|(line, message)| RustView {
                    path: path.clone(),
                    line,
                    message,
                }),
        );
    }
    for logic in logic {
        found.extend(
            built_in(&rust_source::tokens(&logic.source))
                .into_iter()
                .map(|(line, message)| RustView {
                    path: logic.path.clone(),
                    line: logic.first_line + line - 1,
                    message,
                }),
        );
    }
    found.extend(
        views
            .widgets
            .iter()
            .filter(|module| !widgets.contains(*module))
            .map(|module| without_a_widget(package_dir, module)),
    );
    found
}

fn without_a_widget(package_dir: &Path, module: &str) -> RustView {
    let path = package_dir.join(crate::MANIFEST_FILENAME);
    let line = std::fs::read_to_string(&path)
        .ok()
        .and_then(|manifest| {
            manifest
                .lines()
                .position(|line| line.contains(&format!("\"{module}\"")))
        })
        .map_or(1, |at| at + 1);
    RustView {
        path,
        line,
        message: format!(
            "`[telar.views] widgets` names `{module}`, which holds no widget written by hand, a type that is a `LayoutItem` or a `Component`: take it off the list"
        ),
    }
}

/// The module a file of `src` is, as a path from the crate root.
fn module_name(src: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(src).unwrap_or(path).with_extension("");
    let mut names: Vec<String> = inside
        .iter()
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    if names.last().is_some_and(|name| name == "mod") {
        names.pop();
    }
    names.join("::")
}

/// Whether `tokens` make a type a [`WIDGET_TRAITS`] one.
fn holds_a_widget(tokens: &[Token]) -> bool {
    tokens.windows(2).any(|pair| {
        pair[1].is_word("for")
            && WIDGET_TRAITS
                .iter()
                .any(|implemented| pair[0].is_word(implemented))
    })
}

/// The directory of each module `path` declares for tests or previews alone, which with `.rs` on its end is the module's own file.
fn exempt_modules(path: &Path, tokens: &[Token]) -> Vec<PathBuf> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let inside = dir.join(path.file_stem().unwrap_or_default());
    exempt_ranges(tokens)
        .into_iter()
        .flat_map(|(from, to)| tokens[from..to].windows(3))
        .filter(|declared| declared[0].is_word("mod") && declared[2].is_punct(';'))
        .filter_map(|declared| declared[1].ident())
        .flat_map(|name| [dir.join(name), inside.join(name)])
        .collect()
}

/// Where `tokens` hold what only a test or a preview compiles: each item under a `#[cfg(…)]` that asks for one, and what `telar::__previews!` takes.
fn exempt_ranges(tokens: &[Token]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        let end = match opens(tokens, at) {
            Opens::Previews(body) => closed(tokens, body),
            Opens::Conditional(item) => item_end(tokens, item),
            Opens::Nothing => {
                at += 1;
                continue;
            }
        };
        ranges.push((at, end));
        at = end;
    }
    ranges
}

enum Opens {
    Previews(usize),
    Conditional(usize),
    Nothing,
}

fn opens(tokens: &[Token], at: usize) -> Opens {
    let punct = |ahead: usize, c| tokens.get(at + ahead).is_some_and(|t| t.is_punct(c));
    if tokens[at].is_word("__previews") && punct(1, '!') && punct(2, '{') {
        return Opens::Previews(at + 2);
    }
    let is_cfg =
        punct(0, '#') && punct(1, '[') && tokens.get(at + 2).is_some_and(|t| t.is_word("cfg"));
    if !is_cfg {
        return Opens::Nothing;
    }
    let end = closed(tokens, at + 1);
    let condition = &tokens[at..end];
    let asks = condition
        .iter()
        .any(|t| t.is_word("test") || t.string() == Some("previews"));
    match asks && !condition.iter().any(|t| t.is_word("not")) {
        true => Opens::Conditional(end),
        false => Opens::Nothing,
    }
}

/// Past the bracket that closes the one at `open`.
fn closed(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        if ['(', '[', '{'].iter().any(|&c| token.is_punct(c)) {
            depth += 1;
        } else if [')', ']', '}'].iter().any(|&c| token.is_punct(c)) {
            depth -= 1;
            if depth == 0 {
                return at + 1;
            }
        }
    }
    tokens.len()
}

/// Past the item that starts at `from`, at its `;` or the brace that closes its body.
fn item_end(tokens: &[Token], from: usize) -> usize {
    let mut at = from;
    while at < tokens.len() {
        if tokens[at].is_punct(';') {
            return at + 1;
        }
        if tokens[at].is_punct('{') {
            return closed(tokens, at);
        }
        at = match tokens[at].is_punct('(') || tokens[at].is_punct('[') {
            true => closed(tokens, at),
            false => at + 1,
        };
    }
    tokens.len()
}

/// Each line of `tokens` that builds a view, once however much it builds, with what to write instead.
fn built_in(tokens: &[Token]) -> Vec<(usize, String)> {
    let exempt = exempt_ranges(tokens);
    let mut found: Vec<(usize, String)> = Vec::new();
    for at in 0..tokens.len() {
        if exempt.iter().any(|(from, to)| (*from..*to).contains(&at)) {
            continue;
        }
        let Some(built) = built_at(tokens, at) else {
            continue;
        };
        let line = tokens[at].line;
        if found.last().is_none_or(|(last, _)| *last != line) {
            found.push((
                line,
                format!("{built} is a view built in Rust: write it in a `[view]`"),
            ));
        }
    }
    found
}

/// What the name at `at` builds of a view, as a person would call it.
fn built_at(tokens: &[Token], at: usize) -> Option<String> {
    let name = tokens[at].ident()?;
    if name == "box_item" {
        let called = tokens.get(at + 1).is_some_and(|t| t.is_punct('('));
        let declared = at > 0 && tokens[at - 1].is_word("fn");
        return (called && !declared).then(|| "`box_item(…)`".to_string());
    }
    let call = associated(tokens, at + 1)?;
    let builds = match name.strip_suffix("Props") {
        Some(_) => call == "props",
        None => {
            VIEW_ITEMS.contains(&name)
                || WRAPPERS
                    .iter()
                    .any(|(wrapper, calls)| *wrapper == name && calls.contains(&call))
        }
    };
    builds.then(|| format!("`{name}::{call}(…)`"))
}

/// The function named after a type whose name ends before `at`: `new` in `::new` and in `::<T>::new`. `None` for a variant or a constant, which begin in a capital.
fn associated(tokens: &[Token], at: usize) -> Option<&str> {
    let colons = |at: usize| (0..2).all(|i| tokens.get(at + i).is_some_and(|t| t.is_punct(':')));
    if !colons(at) {
        return None;
    }
    let mut from = at + 2;
    if tokens.get(from).is_some_and(|t| t.is_punct('<')) {
        let mut depth = 0usize;
        while let Some(token) = tokens.get(from) {
            depth += usize::from(token.is_punct('<'));
            depth -= usize::from(token.is_punct('>') && depth > 0);
            from += 1;
            if depth == 0 {
                break;
            }
        }
        if !colons(from) {
            return None;
        }
        from += 2;
    }
    let name = tokens.get(from)?.ident()?;
    name.starts_with(|c: char| c.is_ascii_lowercase())
        .then_some(name)
}

#[cfg(test)]
#[path = "rust_views.test.rs"]
mod tests;
