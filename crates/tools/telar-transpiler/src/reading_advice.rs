//! What to write where a view's body takes for a value a name that is a reading of one, as the names a reconciled loop or a reactive branch binds are.

use std::ops::Range;

use telar_parser::{LinePart, LoopItem, RsxDocument, ViewNode, line_parts, match_arm_lines};

use crate::logic::view_let;
use crate::rust::{arm_bindings, condition_bindings};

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
    let at = line.checked_sub(1)?;
    let text = source.lines().nth(at)?;
    let prose: Vec<Range<usize>> = line_parts(text, match_arm_lines(source)[at])
        .into_iter()
        .filter(|(_, part)| *part == LinePart::Words)
        .map(|(words, _)| words)
        .collect();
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
        if let Some(written) = bare_use(text, &prose, name) {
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
                let names = condition_bindings(&block.condition);
                inside(names, reading(&block.condition), scope, |scope| {
                    visit(&block.then_branch, scope, source, see);
                });
                if let Some(other) = &block.else_branch {
                    visit(other, scope, source, see);
                }
            }
            ViewNode::ForBlock(block) => {
                see(block.line, scope);
                let names = arm_bindings(&block.pattern);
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
                    let names = arm_bindings(&arm.pattern);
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
                let names = view_let(&stmt.source).into_iter();
                let names = names.flat_map(|declared| declared.names);
                scope.extend(names.map(|bound| (bound.name, Bound::Value)));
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

/// The first place `text` names `name` outside its `prose`, without its `$` and without taking the value out of it, with the field it goes on to: `todo.label`.
fn bare_use(text: &str, prose: &[Range<usize>], name: &str) -> Option<String> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let bound_here = view_let(text)
        .and_then(|declared| declared.value)
        .unwrap_or(0);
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

#[cfg(test)]
#[path = "reading_advice.test.rs"]
mod tests;
