//! Where a struct a component is built around, its `Props` or its `Context`, is declared in the Rust of `[logic]`.

use std::ops::Range;

use telar_project::naming::is_ident_byte;

use crate::lexer::code_bytes;

/// A struct declared at the top level of a `[logic]` zone, in byte offsets of that zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDeclaration {
    /// Its first and its last line, 0-based, the attributes and comments directly above it included.
    pub lines: (usize, usize),
    /// What it holds.
    pub body: StructBody,
    /// Where its name starts.
    pub(crate) name: usize,
    /// What stands between the `<` and the `>` after its name.
    pub(crate) generics: Option<Range<usize>>,
    /// Its `where` and the bounds after it, up to its body or its `;`.
    pub(crate) where_clause: Option<Range<usize>>,
    /// Past its closing `}` or its `;`.
    pub(crate) end: usize,
}

/// What a declared struct holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StructBody {
    /// Nothing: `struct Props;`.
    Unit,
    /// Fields with no names: `struct Context(u8);`.
    Tuple,
    /// Named fields, with where they stand between the braces.
    Named(Range<usize>),
}

/// The struct `name` declared at the top level of `logic`, read as Rust: a brace in a text, a comment or a bound is none of its own, and one declared inside a function or a module is not it. `None` when there is none, or the one there is never ends.
pub fn struct_declaration(logic: &str, name: &str) -> Option<StructDeclaration> {
    let mut depth = 0i32;
    let named = code_bytes(logic, 0).find_map(|(at, byte)| {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = (depth - 1).max(0),
            b's' if depth == 0 && word_at(logic, at) == "struct" => {
                let named = next_code(logic, at + "struct".len())?;
                return (word_at(logic, named) == name).then_some(named);
            }
            _ => {}
        }
        None
    })?;
    read_from_name(logic, named, name.len())
}

fn read_from_name(logic: &str, name: usize, len: usize) -> Option<StructDeclaration> {
    let bytes = logic.as_bytes();
    let mut at = next_code(logic, name + len)?;
    let generics = match bytes[at] {
        b'<' => {
            let close = closing(logic, at)?;
            let inside = at + 1..close;
            at = next_code(logic, close + 1)?;
            Some(inside)
        }
        _ => None,
    };
    let is_tuple = bytes[at] == b'(';
    if is_tuple {
        at = next_code(logic, closing(logic, at)? + 1)?;
    }
    let where_clause = match word_at(logic, at) {
        "where" => {
            let bounds = at;
            at = body_or_semicolon(logic, at)?;
            Some(bounds..at)
        }
        _ => None,
    };
    let (body, last) = match bytes[at] {
        b'{' if !is_tuple => {
            let close = closing(logic, at)?;
            (StructBody::Named(at + 1..close), close)
        }
        b';' if is_tuple => (StructBody::Tuple, at),
        b';' => (StructBody::Unit, at),
        _ => return None,
    };
    Some(StructDeclaration {
        lines: (line_above(logic, name), line_of(logic, last)),
        body,
        name,
        generics,
        where_clause,
        end: last + 1,
    })
}

fn line_of(logic: &str, at: usize) -> usize {
    logic[..at].matches('\n').count()
}

/// The first of the attribute and comment lines directly above the declaration at `at`, or its own line: a doc comment left behind would land on whatever statement follows.
fn line_above(logic: &str, at: usize) -> usize {
    let declared = line_of(logic, at);
    let above: Vec<&str> = logic.lines().take(declared).collect();
    let said = above
        .iter()
        .rev()
        .take_while(|line| {
            let line = line.trim_start();
            line.starts_with('#') || line.starts_with("//")
        })
        .count();
    declared - said
}

/// The word that starts at `at`, empty where none does.
fn word_at(logic: &str, at: usize) -> &str {
    let bytes = logic.as_bytes();
    if at > 0 && is_ident_byte(bytes[at - 1]) {
        return "";
    }
    let len = bytes[at..]
        .iter()
        .take_while(|&&b| is_ident_byte(b))
        .count();
    &logic[at..at + len]
}

fn next_code(logic: &str, from: usize) -> Option<usize> {
    code_bytes(logic, from)
        .find(|(_, byte)| !byte.is_ascii_whitespace())
        .map(|(at, _)| at)
}

/// Follows the brackets of a stretch of Rust. A `<` is one only outside the others, where no comparison can stand, and the `>` of a `->` closes none.
#[derive(Default)]
struct Brackets {
    depth: i32,
    angles: i32,
    last: Option<(usize, u8)>,
}

impl Brackets {
    fn take(&mut self, at: usize, byte: u8) {
        let arrow = self.last == at.checked_sub(1).map(|before| (before, b'-'));
        match byte {
            b'(' | b'[' | b'{' => self.depth += 1,
            b')' | b']' | b'}' => self.depth -= 1,
            b'<' if self.depth == 0 => self.angles += 1,
            b'>' if self.depth == 0 && !arrow => self.angles -= 1,
            _ => {}
        }
        self.last = Some((at, byte));
    }

    fn all_closed(&self) -> bool {
        self.depth == 0 && self.angles == 0
    }
}

/// Where what opens at `open` closes.
fn closing(logic: &str, open: usize) -> Option<usize> {
    let mut brackets = Brackets::default();
    code_bytes(logic, open).find_map(|(at, byte)| {
        brackets.take(at, byte);
        brackets.all_closed().then_some(at)
    })
}

/// The `{` or the `;` that ends the bounds that start at `from`.
fn body_or_semicolon(logic: &str, from: usize) -> Option<usize> {
    let mut brackets = Brackets::default();
    code_bytes(logic, from).find_map(|(at, byte)| {
        if brackets.all_closed() && matches!(byte, b'{' | b';') {
            return Some(at);
        }
        brackets.take(at, byte);
        None
    })
}

#[cfg(test)]
#[path = "declaration.test.rs"]
mod tests;
