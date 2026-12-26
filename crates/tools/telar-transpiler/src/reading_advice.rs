//! What to write where a view's body takes for a value a name that is a reading of one, as the names a reconciled loop or a reactive branch binds are.

use telar_parser::{LoopItem, RsxDocument, ViewNode};

use crate::rust::{arm_bindings, condition_bindings, let_bindings};

/// The types rustc says such a name is held as.
const READINGS: [&str; 2] = ["ReadSignal<", "Memo<"];

/// The calls that take the value out of a reading, or read it on purpose, so a name followed by one is no mistake.
const READS: [&str; 4] = ["peek", "get", "with", "peek_with"];

/// What a name bound on the way to a line stands for there.
#[derive(Clone, Copy, PartialEq)]
enum Bound {
    Item,
    Branch,
    Value,
}

/// The help an error on 1-based `line` of `source` needs where it comes of a name written bare that reads its value with a `$`: "`todo` is a reading of the item: write `$todo.label`". `said` is what rustc said, which names the type of a reading in every such error; `None` for any other.
pub fn reading_advice(source: &str, line: usize, said: &str) -> Option<String> {
    if !READINGS.iter().any(|reading| said.contains(reading)) {
        return None;
    }
    let document = telar_parser::parse(source).ok()?;
    let bound = bound_at(&document, source, line);
    let text = source.lines().nth(line.checked_sub(1)?)?;
    let mut seen: Vec<&str> = Vec::new();
    for (name, stands_for) in bound.iter().rev() {
        if seen.contains(&name.as_str()) {
            continue;
        }
        seen.push(name);
        let of = match stands_for {
            Bound::Item => "the item",
            Bound::Branch => "what its branch matched",
            Bound::Value => continue,
        };
        if let Some(written) = bare_use(text, name) {
            return Some(format!("`{name}` is a reading of {of}: write `${written}`"));
        }
    }
    None
}

type Scope = Vec<(String, Bound)>;

/// Every name bound around `line`, the innermost last.
fn bound_at(document: &RsxDocument, source: &str, line: usize) -> Scope {
    let mut nearest = (0, Scope::new());
    let named = document.named_views.iter().map(|view| {
        let handed = view
            .params
            .iter()
            .map(|param| (param.name.clone(), Bound::Value));
        (&view.body, handed.collect())
    });
    let bodies = std::iter::once((&document.view.nodes, Scope::new()))
        .chain(named)
        .chain(
            document
                .previews
                .iter()
                .map(|preview| (&preview.body, Scope::new())),
        );
    for (body, mut scope) in bodies {
        visit(body, &mut scope, source, &mut |at, scope| {
            if at <= line && at >= nearest.0 {
                nearest = (at, scope.clone());
            }
        });
    }
    nearest.1
}

/// Hands `see` the line each node begins on and the names in scope there.
fn visit(nodes: &[ViewNode], scope: &mut Scope, source: &str, see: &mut impl FnMut(usize, &Scope)) {
    let outer = scope.len();
    for node in nodes {
        match node {
            ViewNode::Element(element) => {
                see(element.line, scope);
                visit(&element.children, scope, source, see);
            }
            ViewNode::IfBlock(block) => {
                see(block.line, scope);
                let names = condition_bindings(&block.condition).unwrap_or_default();
                inside(names, reading(&block.condition), scope, |scope| {
                    visit(&block.then_branch, scope, source, see);
                });
                if let Some(other) = &block.else_branch {
                    visit(other, scope, source, see);
                }
            }
            ViewNode::ForBlock(block) => {
                see(block.line, scope);
                let names = arm_bindings(&block.pattern).unwrap_or_default();
                let stands_for = match block.item() {
                    LoopItem::Signal => Bound::Item,
                    LoopItem::Value => Bound::Value,
                };
                inside(names, stands_for, scope, |scope| {
                    visit(&block.body, scope, source, see);
                });
            }
            ViewNode::MatchBlock(block) => {
                see(block.line, scope);
                for arm in &block.arms {
                    see(arm.line, scope);
                    let names = arm_bindings(&arm.pattern).unwrap_or_default();
                    inside(names, reading(&block.scrutinee), scope, |scope| {
                        visit(&arm.body, scope, source, see);
                    });
                }
            }
            ViewNode::Placement(placement) => {
                see(placement.line, scope);
                let names = placement.params.iter().map(|param| param.name.clone());
                inside(names.collect(), Bound::Value, scope, |scope| {
                    visit(&placement.body, scope, source, see);
                });
            }
            ViewNode::LetStmt(stmt) => {
                see(source[..stmt.source_start].matches('\n').count() + 1, scope);
                let names = let_bindings(&stmt.source.replace('$', "")).unwrap_or_default();
                scope.extend(names.into_iter().map(|name| (name, Bound::Value)));
            }
            ViewNode::Comment(_) => {}
        }
    }
    scope.truncate(outer);
}

fn inside(names: Vec<String>, stands_for: Bound, scope: &mut Scope, body: impl FnOnce(&mut Scope)) {
    let outer = scope.len();
    scope.extend(names.into_iter().map(|name| (name, stands_for)));
    body(scope);
    scope.truncate(outer);
}

/// What a pattern taking `read` apart binds: readings where it reads a signal, values otherwise.
fn reading(read: &str) -> Bound {
    match read.contains('$') {
        true => Bound::Branch,
        false => Bound::Value,
    }
}

/// The first place `text` names `name` without its `$` and without taking the value out of it, with the field it goes on to: `todo.label`.
fn bare_use(text: &str, name: &str) -> Option<String> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let bound_here = match text.trim_start().starts_with("let ") {
        true => text.find('=').unwrap_or(0),
        false => 0,
    };
    let prose = prose_of(text);
    text.match_indices(name).find_map(|(at, _)| {
        if at < bound_here || prose.iter().any(|words| words.contains(&at)) {
            return None;
        }
        let before = text[..at].chars().next_back();
        let rest = &text[at + name.len()..];
        if before.is_some_and(|c| is_word(c) || c == '$' || c == '.') || rest.starts_with(is_word) {
            return None;
        }
        // An attribute's own key, `name:value`, rather than the name.
        if rest.starts_with(':') && !rest.starts_with("::") {
            return None;
        }
        let field: String = match rest.strip_prefix('.') {
            Some(field) => field.chars().take_while(|c| is_word(*c)).collect(),
            None => return Some(name.to_string()),
        };
        if READS.contains(&field.as_str()) {
            return None;
        }
        match field.as_str() {
            "clone" => Some(name.to_string()),
            _ => Some(format!("{name}.{field}")),
        }
    })
}

/// The byte ranges of `text` that are words of a string rather than the Rust between its braces.
fn prose_of(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut prose = Vec::new();
    let mut from = None;
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' if depth == 0 => {
                quoted = !quoted;
                match quoted {
                    true => from = Some(at),
                    false => prose.extend(from.take().map(|from| from..at)),
                }
            }
            '{' if quoted => {
                depth += 1;
                prose.extend(from.take().map(|from| from..at));
            }
            '}' if quoted && depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    from = Some(at);
                }
            }
            _ => {}
        }
    }
    prose
}

#[cfg(test)]
#[path = "reading_advice.test.rs"]
mod tests;
