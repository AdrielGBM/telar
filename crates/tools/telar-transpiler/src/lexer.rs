//! Scanning hand-written Rust: what is code and what is a literal, so an identifier search does not match inside a string.
//!
//! Split from the naming conventions in [`telar_project::naming`]: those say what a generated name looks like and are read by the macro that places the output, while these read the `[logic]` Rust an author wrote and only codegen does that.

use telar_project::naming::is_ident_byte;

/// If a string, character or byte literal or a comment opens at byte `i` of `code`, the index just past it, so an identifier scan skips its contents — a name embedded in `"text"` or `// note` is not a real reference to it. Shared by every scan here, so they agree on what is code.
///
/// A `//` ends at its newline, not at the end of the input: these scanners run over whole `[logic]` blocks, where swallowing the rest of the snippet would hide every signal declared after the first comment.
pub(crate) fn literal_or_comment_end(code: &str, i: usize) -> Option<usize> {
    let bytes = code.as_bytes();
    match (bytes[i], bytes.get(i + 1)) {
        (b'/', Some(b'/')) => Some(
            bytes[i..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |n| i + n),
        ),
        (b'/', Some(b'*')) => Some(block_comment_end(bytes, i)),
        _ => telar_parser::literal_end(code, i, bytes.len()),
    }
}

/// Past the block comment that opens at `open`, those inside it included, or the end of the input where it is never closed.
fn block_comment_end(bytes: &[u8], open: usize) -> usize {
    let mut depth = 0;
    let mut at = open;
    while let Some(pair) = bytes.get(at..at + 2) {
        match pair {
            b"/*" => depth += 1,
            b"*/" => depth -= 1,
            _ => {
                at += 1;
                continue;
            }
        }
        at += 2;
        if depth == 0 {
            return at;
        }
    }
    bytes.len()
}

/// Every byte of `code` from `from` on that is neither in a literal nor in a comment, with where it stands.
pub(crate) fn code_bytes(code: &str, from: usize) -> impl Iterator<Item = (usize, u8)> + '_ {
    let mut at = from;
    std::iter::from_fn(move || {
        while at < code.len() {
            if let Some(end) = literal_or_comment_end(code, at) {
                at = end;
                continue;
            }
            at += 1;
            return Some((at - 1, code.as_bytes()[at - 1]));
        }
        None
    })
}

/// `code` with a space where each comment stood, so what it holds around them can be read on its own.
pub(crate) fn without_comments(code: &str) -> String {
    let mut kept = String::with_capacity(code.len());
    let (mut from, mut at) = (0, 0);
    while at < code.len() {
        match literal_or_comment_end(code, at) {
            Some(end) if code.as_bytes()[at] == b'/' => {
                kept.push_str(&code[from..at]);
                kept.push(' ');
                (from, at) = (end, end);
            }
            Some(end) => at = end,
            None => at += 1,
        }
    }
    kept.push_str(&code[from..]);
    kept
}

/// `code`, a type or a bound, as written but for its comments and its line breaks.
pub(crate) fn on_one_line(code: &str) -> String {
    let bare = without_comments(code);
    let words: Vec<&str> = bare.split_whitespace().collect();
    words.join(" ")
}

/// Net change in bracket depth for `line` — `(`/`[`/`{` open, `)`/`]`/`}` close — and the last code byte on it, with literals and comments skipped.
pub(crate) fn bracket_delta_and_last_byte(line: &str) -> (i32, Option<u8>) {
    let bytes = line.as_bytes();
    let mut depth = 0i32;
    let mut last = None;
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = literal_or_comment_end(line, i) {
            if bytes[i] != b'/' {
                last = Some(b'"');
            }
            i = end;
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if !bytes[i].is_ascii_whitespace() {
            last = Some(bytes[i]);
        }
        i += 1;
    }
    (depth, last)
}

/// Index one past the last line of the Rust statement beginning at `lines[start]`. A line comment is a unit of its own. A statement ends on a line that leaves every bracket closed and finishes with `;` or `}`, unless the next code line continues it (`.method()`, `?`, `else`). A formatter is free to break `let x =` from its value or a method chain across lines.
pub(crate) fn statement_end(lines: &[&str], start: usize) -> usize {
    if lines[start].trim_start().starts_with("//") {
        return start + 1;
    }
    let mut depth = 0i32;
    for (k, line) in lines.iter().enumerate().skip(start) {
        let (delta, last) = bracket_delta_and_last_byte(line);
        depth += delta;
        if depth > 0 || !matches!(last, Some(b';' | b'}')) {
            continue;
        }
        let next = lines[k + 1..]
            .iter()
            .map(|l| l.trim_start())
            .find(|l| !l.is_empty());
        let continues =
            next.is_some_and(|l| l.starts_with('.') || l.starts_with('?') || l.starts_with("else"));
        if !continues {
            return k + 1;
        }
    }
    lines.len()
}

/// Whether `code` references `ident` as a whole-word identifier, skipping string/char literals and line comments (a name that appears only inside `"..."` or after `//` is not a reference).
pub(crate) fn contains_ident(code: &str, ident: &str) -> bool {
    ident_positions(code, ident).next().is_some()
}

/// Byte offset of every whole-word `ident` in `code` outside literals and comments, in source order.
pub(crate) fn ident_positions<'a>(
    code: &'a str,
    ident: &'a str,
) -> impl Iterator<Item = usize> + 'a {
    let bytes = code.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            if let Some(end) = literal_or_comment_end(code, i) {
                i = end;
                continue;
            }
            let at = i;
            i += code[at..].chars().next().map_or(1, char::len_utf8);
            if code[at..].starts_with(ident)
                && (at == 0 || !is_ident_byte(bytes[at - 1]))
                && bytes
                    .get(at + ident.len())
                    .is_none_or(|&b| !is_ident_byte(b))
            {
                return Some(at);
            }
        }
        None
    })
}

#[cfg(all(test, feature = "transpile"))]
#[path = "lexer.test.rs"]
mod tests;
