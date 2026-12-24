//! The `[logic]` zone: statement-level Rust wrapped into a synthetic item so `rustfmt` will take it, then unwrapped again.

use std::ops::Range;

use super::INDENT;
use super::rustfmt::rustfmt_stdin;
use crate::highlight::{SyntaxKind, line_ranges, rust_attributes_and_comments, rust_strings};

/// Synthetic wrapper used to make the statement-level `[logic]` zone a valid Rust item for `rustfmt`.
pub(super) const WRAPPER_FN: &str = "__rsx_fmt_logic_wrapper";

pub(super) fn format_logic_section(logic: &str) -> String {
    format_rust_zone("[logic]", logic)
}

/// Formats a zone of statement-level Rust under its `header`: `[logic]`, or a preview's `[play]`.
pub(super) fn format_rust_zone(header: &str, source: &str) -> String {
    let body = run_rustfmt_on_logic(source).unwrap_or_else(|| source.trim_end().to_string());
    let body = body.trim_end();
    if body.is_empty() {
        header.to_string()
    } else {
        format!("{header}\n{body}")
    }
}

/// Reformats a zone of statement-level Rust with `rustfmt`. Returns `None` (so the caller keeps the source verbatim) when `rustfmt` is missing, rejects the input or changes a string, which it may only move along with a `use` it sorts: it takes the body of some macros for text, and indents the lines of a string in it like any other.
pub(super) fn run_rustfmt_on_logic(logic: &str) -> Option<String> {
    let logic = logic.trim_end();
    if logic.trim().is_empty() {
        return None;
    }

    // What rustfmt gives up on it leaves in the columns it was in, so the code goes in with the indent that comes off it after.
    let indented: String = lines(logic)
        .map(|(line, in_a_string)| match in_a_string || line.is_empty() {
            true => format!("{line}\n"),
            false => format!("{INDENT}{line}\n"),
        })
        .collect();
    let wrapped = format!("fn {WRAPPER_FN}() {{\n{indented}}}\n");
    let formatted = rustfmt_stdin(&wrapped).ok()?;
    unwrap_logic(&formatted).filter(|body| strings(body) == strings(logic))
}

/// Strips the synthetic wrapper function and one level of indentation that `rustfmt` added, and turns preview sentinel comments back into attributes.
pub(super) fn unwrap_logic(formatted: &str) -> Option<String> {
    let lines: Vec<(&str, bool)> = lines(formatted).collect();
    let (first, _) = lines.first()?;
    if !first.trim_start().starts_with(&format!("fn {WRAPPER_FN}")) {
        return None;
    }
    // Anything after the closing brace of the wrapper is code that a brace too many in the zone put outside it.
    let close = lines
        .iter()
        .rposition(|(line, _)| !line.trim().is_empty())?;
    if lines[close].0 != "}" {
        return None;
    }

    // Only what a brace too many put outside the wrapper starts in its first columns.
    let mut body = Vec::with_capacity(close);
    for &(line, in_a_string) in lines.iter().take(close).skip(1) {
        match line.strip_prefix(INDENT) {
            _ if in_a_string => body.push(line),
            Some(line) => body.push(line),
            None if line.trim().is_empty() => body.push(line),
            None => return None,
        }
    }

    Some(body.join("\n").trim_end().to_string())
}

/// The lines of `source`, each with whether it starts inside a string, whose spaces are its own.
fn lines(source: &str) -> impl Iterator<Item = (&str, bool)> {
    let strings = rust_strings(source);
    source
        .lines()
        .zip(line_ranges(source))
        .map(move |(line, range)| {
            let in_a_string = strings
                .iter()
                .any(|string| string.start < range.start && range.start < string.end);
            (line, in_a_string)
        })
}

/// The strings of some Rust, but for the `"C"` of an `extern`, which `rustfmt` writes where it is left out.
#[derive(PartialEq)]
struct Strings<'a> {
    in_order: Vec<&'a str>,
    /// Those in the attributes of the declarations `rustfmt` sorts, sorted as well.
    of_declarations: Vec<&'a str>,
}

fn strings(source: &str) -> Strings<'_> {
    let is_default_abi = |string: &Range<usize>| {
        &source[string.clone()] == "\"C\"" && source[..string.start].trim_end().ends_with("extern")
    };
    let declared = attributes_of_declarations(source);
    let is_declared = |string: &Range<usize>| {
        declared
            .iter()
            .any(|attribute| attribute.contains(&string.start))
    };
    let strings = rust_strings(source)
        .into_iter()
        .filter(|string| !is_default_abi(string));
    let (of_declarations, in_order): (Vec<_>, Vec<_>) = strings.partition(is_declared);
    let text = |strings: Vec<Range<usize>>| {
        strings
            .into_iter()
            .map(|string| &source[string])
            .collect::<Vec<_>>()
    };
    let mut of_declarations = text(of_declarations);
    of_declarations.sort_unstable();
    Strings {
        in_order: text(in_order),
        of_declarations,
    }
}

fn attributes_of_declarations(source: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut declares_from = None;
    for (range, kind) in rust_attributes_and_comments(source).into_iter().rev() {
        let after = source[range.end..].trim_start();
        if declares_from == Some(source.len() - after.len()) || is_sorted_declaration(after) {
            declares_from = Some(range.start);
            if kind == SyntaxKind::Attribute {
                found.push(range);
            }
        }
    }
    found
}

/// Whether `source` begins with a `use`, a `mod` of another file or an `extern crate`, which `rustfmt` sorts among those beside it.
fn is_sorted_declaration(source: &str) -> bool {
    let after = match after_word(source, "pub") {
        Some(public) => match public
            .strip_prefix('(')
            .and_then(|scope| scope.split_once(')'))
        {
            Some((_, after)) => after.trim_start(),
            None => public,
        },
        None => source,
    };
    let is_mod_elsewhere = |name: &str| {
        name.find(['{', ';'])
            .is_some_and(|end| name[end..].starts_with(';'))
    };
    after_word(after, "use").is_some()
        || after_word(after, "mod").is_some_and(is_mod_elsewhere)
        || after_word(after, "extern").is_some_and(|after| after_word(after, "crate").is_some())
}

fn after_word<'a>(source: &'a str, word: &str) -> Option<&'a str> {
    let after = source.strip_prefix(word)?;
    let ends = !after.starts_with(|c: char| c.is_alphanumeric() || c == '_');
    ends.then(|| after.trim_start())
}
