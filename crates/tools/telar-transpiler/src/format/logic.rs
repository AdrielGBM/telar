//! A zone of statement-level Rust, `[logic]` or a preview's `[play]`: wrapped into a synthetic item so `rustfmt` will take it, then unwrapped again.

use std::ops::Range;

use telar_parser::{SyntaxKind, read_rust};

use super::rustfmt::rustfmt_stdin;
use super::{INDENT, LeftZone};
use crate::declaration::{FieldDeclaration, struct_declaration};
use crate::lexer::literal_or_comment_end;

/// Synthetic wrapper used to make a statement-level zone a valid Rust item for `rustfmt`.
const WRAPPER_FN: &str = "__rsx_fmt_logic_wrapper";

/// The line that parts one default of a prop from the next where `rustfmt` is handed them together.
const NEXT_DEFAULT: &str = "// __rsx_fmt_next_default";

const LET: &str = "let ";

/// Formats a zone of statement-level Rust under its `header`, written from the 1-based `line` of the file on. One `rustfmt` does not take keeps its text and joins `left`, with the reason.
pub(super) fn format_rust_zone(
    header: &'static str,
    source: &str,
    line: usize,
    left: &mut Vec<LeftZone>,
) -> String {
    let source = source.trim_end();
    if source.is_empty() {
        return header.to_string();
    }
    let body = formatted_zone(source).unwrap_or_else(|reason| {
        left.push(LeftZone {
            header,
            line,
            reason,
        });
        source.to_string()
    });
    format!("{header}\n{}", body.trim_end())
}

fn formatted_zone(zone: &str) -> Result<String, String> {
    let defaulted: Vec<FieldDeclaration> = props_fields(zone)
        .into_iter()
        .filter(|field| field.default.is_some())
        .collect();
    let mut bare = zone.to_string();
    for field in defaulted.iter().rev() {
        bare.replace_range(field.ty_end..field.end, "");
    }
    let mut body = run_rustfmt(&bare)?;
    if !defaulted.is_empty() {
        body = with_defaults(zone, body)?;
    }
    with_strings_of(zone, body)
}

/// The fields `Props` declares in `zone`: the one struct whose fields take an inline `= expr`, which is no Rust.
fn props_fields(zone: &str) -> Vec<FieldDeclaration> {
    let declared = struct_declaration(zone, "Props");
    declared.map_or_else(Vec::new, |declared| declared.fields(zone))
}

/// `body`, what `rustfmt` made of `zone` without the defaults of its props, with each of them back, laid out as the `let` it reads like: `name: Type = expr`.
fn with_defaults(zone: &str, mut body: String) -> Result<String, String> {
    let (written, formatted) = (props_fields(zone), props_fields(&body));
    if written.len() != formatted.len() {
        return Err("a prop was lost while formatting `Props`".to_string());
    }
    let defaulted: Vec<_> = written
        .iter()
        .zip(&formatted)
        .filter(|(field, _)| field.default.is_some())
        .collect();
    let past_name = |field: &FieldDeclaration| field.at + field.name.len();
    let mut lets = String::from("{\n");
    for (field, placed) in &defaulted {
        // A placeholder as wide as what is written before the type, so what follows it breaks where it would in the struct.
        let line = body[..placed.at].rfind('\n').map_or(0, |at| at + 1);
        let width = body[line..past_name(placed)].trim_start().chars().count();
        let name = "_".repeat(width.saturating_sub(LET.len()).max(1));
        let rest = &zone[past_name(field)..field.end];
        lets.push_str(&format!("{NEXT_DEFAULT}\n    {LET}{name}{rest};\n"));
    }
    lets.push('}');
    let lets = run_rustfmt(&lets)?;
    let lets = lets
        .strip_prefix("{\n")
        .and_then(|lets| lets.strip_suffix("\n}"))
        .ok_or("the defaults of `Props` were lost while formatting them")?;
    let texts: Vec<&str> = lets.split(NEXT_DEFAULT).skip(1).collect();
    if texts.len() != defaulted.len() {
        return Err("a default of `Props` was lost while formatting them".to_string());
    }
    for ((_, placed), text) in defaulted.iter().zip(texts).rev() {
        let text = text
            .trim()
            .strip_prefix(LET)
            .and_then(|text| text.strip_suffix(';'))
            .ok_or("a default of `Props` was changed while formatting it")?;
        body.replace_range(past_name(placed)..placed.end, text.trim_start_matches('_'));
    }
    Ok(body)
}

fn run_rustfmt(zone: &str) -> Result<String, String> {
    // What rustfmt gives up on it leaves in the columns it was in, so the code goes in with the indent that comes off it after.
    let indented: String = lines(zone)
        .map(|(line, in_a_string)| match in_a_string || line.is_empty() {
            true => format!("{line}\n"),
            false => format!("{INDENT}{line}\n"),
        })
        .collect();
    let formatted = rustfmt_stdin(&format!("fn {WRAPPER_FN}() {{\n{indented}}}\n"))
        .map_err(|refusal| first_error(&refusal))?;
    unwrap_logic(&formatted).ok_or_else(|| "a `}` closes nothing".to_string())
}

/// The first thing `rustfmt` says is wrong, without where: it counts the lines of what it was handed, which are not those of the file.
fn first_error(refusal: &str) -> String {
    let first = refusal
        .lines()
        .find_map(|line| line.strip_prefix("error: "))
        .or(refusal.lines().next());
    first.unwrap_or("rustfmt refused it").to_string()
}

/// Strips the synthetic wrapper function and one level of the indentation `rustfmt` added.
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

/// `body`, what `rustfmt` made of `zone`, with the spaces its strings had: it takes the body of some macros for text, and indents the lines of a string in it like any other.
fn with_strings_of(zone: &str, mut body: String) -> Result<String, String> {
    let (written, formatted) = (Strings::of(zone), Strings::of(&body));
    let without_indent = |string: &str| {
        let lines = string.split('\n').map(str::trim_start);
        lines.collect::<Vec<_>>().join("\n")
    };
    let is_moved = |(was, is): (&Range<usize>, &Range<usize>)| {
        without_indent(&zone[was.clone()]) == without_indent(&body[is.clone()])
    };
    let are_the_same = written.of_declarations == formatted.of_declarations
        && written.in_order.len() == formatted.in_order.len()
        && written
            .in_order
            .iter()
            .zip(&formatted.in_order)
            .all(is_moved);
    if !are_the_same {
        return Err("rustfmt would change a string in it".to_string());
    }
    for (was, is) in written.in_order.into_iter().zip(formatted.in_order).rev() {
        body.replace_range(is, &zone[was]);
    }
    Ok(body)
}

/// The lines of `source`, each with whether it starts inside a string, whose spaces are its own.
fn lines(source: &str) -> impl Iterator<Item = (&str, bool)> {
    let strings = rust_strings(source);
    let mut start = 0;
    source.split_inclusive('\n').map(move |line| {
        let in_a_string = strings
            .iter()
            .any(|string| string.start < start && start < string.end);
        start += line.len();
        let line = line.strip_suffix('\n').unwrap_or(line);
        (line.strip_suffix('\r').unwrap_or(line), in_a_string)
    })
}

/// The bytes of every string, character and byte literal of some Rust, in order, those of its attributes among them.
fn rust_strings(source: &str) -> Vec<Range<usize>> {
    let mut strings = Vec::new();
    let mut at = 0;
    while at < source.len() {
        let Some(end) = literal_or_comment_end(source, at) else {
            at += 1;
            continue;
        };
        if source.as_bytes()[at] != b'/' {
            strings.push(at..end);
        }
        at = end;
    }
    strings
}

/// The strings of some Rust, but for the `"C"` of an `extern`, which `rustfmt` writes where it is left out.
struct Strings {
    in_order: Vec<Range<usize>>,
    /// Those in the attributes of the declarations `rustfmt` sorts, sorted as well.
    of_declarations: Vec<String>,
}

impl Strings {
    fn of(source: &str) -> Self {
        let is_default_abi = |string: &Range<usize>| {
            &source[string.clone()] == "\"C\""
                && source[..string.start].trim_end().ends_with("extern")
        };
        let declared = attributes_of_declarations(source);
        let is_declared = |string: &Range<usize>| {
            declared
                .iter()
                .any(|attribute| attribute.contains(&string.start))
        };
        let (of_declarations, in_order): (Vec<_>, Vec<_>) = rust_strings(source)
            .into_iter()
            .filter(|string| !is_default_abi(string))
            .partition(is_declared);
        let mut of_declarations: Vec<String> = of_declarations
            .into_iter()
            .map(|string| source[string].to_string())
            .collect();
        of_declarations.sort_unstable();
        Self {
            in_order,
            of_declarations,
        }
    }
}

fn attributes_of_declarations(source: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut declares_from = None;
    for (range, kind) in attributes_and_comments(source).into_iter().rev() {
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

/// The bytes of every attribute and comment of some Rust, in order, each with which of the two it is.
pub(super) fn attributes_and_comments(source: &str) -> Vec<(Range<usize>, SyntaxKind)> {
    let mut all = Vec::new();
    let _ = read_rust(source, 0, &mut |found, _| {
        let is_either = |kind| matches!(kind, SyntaxKind::Attribute | SyntaxKind::Comment);
        all.extend(found.iter().filter(|(_, kind)| is_either(*kind)).cloned());
        std::ops::ControlFlow::Continue(())
    });
    all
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
