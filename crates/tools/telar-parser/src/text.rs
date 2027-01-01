//! The one reader of a string of the markup: where it ends, and which of its bytes are words and which the Rust of its `{…}`.

use std::ops::Range;

use crate::ast::{QuotedText, TextCode};
use crate::literal::{comment_end, literal_end};

/// A string of the markup where it stands in its source. It begins and ends on one line.
#[derive(Debug)]
pub(crate) struct WrittenText {
    /// Where it starts, at its quote or the letter before it.
    pub(crate) start: usize,
    /// Whether it is a `t"…"`, which names a translation and holds no Rust.
    pub(crate) is_key: bool,
    is_raw: bool,
    /// What is between its quotes.
    inside: Range<usize>,
    /// Past its closing quote, or the end of its line where nothing closes it.
    pub(crate) end: usize,
    /// The Rust of each `{…}`, without the braces, the last one up to `end` where its braces are left open.
    pub(crate) code: Vec<Range<usize>>,
    /// Why it cannot be read, in order.
    pub(crate) faults: Vec<Fault>,
}

/// What is wrong with how a string of the markup is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// Its line ends before its closing quote.
    Open,
    /// The `{` of its last code is never closed.
    OpenBraces,
    /// The Rust at `code` is written with a backslash before its quotes, as `plain` is without; `None` where what it stands for cannot be told.
    Escaped {
        code: Range<usize>,
        plain: Option<String>,
    },
}

/// How the refusal of Rust written escaped in the braces of a text begins, for tooling that offers the edit.
pub const ESCAPED_CODE_REFUSED: &str =
    "the code in the braces of a text is Rust as written anywhere else";

impl Fault {
    /// What an author is told about the fault of a string of `source`.
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Open => "unterminated string literal: a text ends at a `\"` on the line it begins on".to_string(),
            Self::OpenBraces => "the braces of this text are never closed: the code in them ends at its own `}`, on the same line and with every bracket and quote in it closed, and a brace that is no code is written twice, `{{`".to_string(),
            Self::Escaped { plain: Some(plain), .. } => format!(
                "{ESCAPED_CODE_REFUSED}, with no backslash before its quotes: write `{{{plain}}}`, or run `cargo telar fmt`, which writes the whole file so"
            ),
            Self::Escaped { plain: None, .. } => format!(
                "{ESCAPED_CODE_REFUSED}, with no backslash outside its own literals: write `{{names.join(\", \")}}`, not `{{names.join(\\\", \\\")}}`"
            ),
        }
    }
}

/// What a `{` is in a string of the markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Braces {
    /// It opens Rust: the text of an element, or the value of an attribute.
    Code,
    /// A character like any other: a name, or what a preview's arg starts as.
    Words,
}

/// Whether a string of the markup, `"…"`, `r"…"` or `t"…"`, starts at `at`.
pub(crate) fn text_starts(source: &str, at: usize) -> bool {
    let rest = &source.as_bytes()[at..];
    [&b"\""[..], b"r\"", b"t\"", b"tr\""]
        .iter()
        .any(|opening| rest.starts_with(opening))
}

/// The string of the markup that starts at `start` and ends by `limit`, or `None` where none starts.
pub(crate) fn read_text(
    source: &str,
    start: usize,
    limit: usize,
    braces: Braces,
) -> Option<WrittenText> {
    if !text_starts(source, start) {
        return None;
    }
    let bytes = source.as_bytes();
    let is_key = bytes[start] == b't';
    let marked = start + usize::from(is_key);
    let is_raw = bytes[marked] == b'r';
    let from = marked + usize::from(is_raw) + 1;
    let holds_code = braces == Braces::Code && !is_key;
    let limit = source[from..limit].find('\n').map_or(limit, |at| from + at);
    let mut text = WrittenText {
        start,
        is_key,
        is_raw,
        inside: from..limit,
        end: limit,
        code: Vec::new(),
        faults: Vec::new(),
    };
    let mut at = from;
    while at < limit {
        let next = bytes.get(at + 1).filter(|_| at + 1 < limit);
        at += match bytes[at] {
            b'\\' if !is_raw && matches!(next, Some(b'"' | b'\\')) => 2,
            b'"' => {
                text.inside.end = at;
                text.end = at + 1;
                return Some(text);
            }
            b'{' if holds_code && next == Some(&b'{') => 2,
            b'{' if holds_code => match text.read_code(source, at + 1) {
                Some(close) => close - at,
                None => return Some(text),
            },
            _ => 1,
        };
    }
    text.faults.push(Fault::Open);
    Some(text)
}

impl WrittenText {
    /// Reads the Rust that begins at `from`, answering where the `}` after it stands, or `None` where there is none and the text ends with its line.
    fn read_code(&mut self, source: &str, from: usize) -> Option<usize> {
        let limit = self.end;
        let closing = closing_brace(&source[..limit], from);
        let is_escaped = match closing {
            Ok(Closing { doubled, .. }) => doubled,
            Err(CodeFault::Backslash) => true,
            Err(CodeFault::Open) => false,
        };
        if is_escaped
            && !self.is_raw
            && let Some((close, plain)) = plain_code(&source[..limit], from)
        {
            self.code.push(from..close);
            self.faults.push(Fault::Escaped {
                code: from..close,
                plain: Some(plain),
            });
            return Some(close);
        }
        match closing {
            Ok(Closing { at, .. }) => {
                self.code.push(from..at);
                Some(at)
            }
            Err(fault) => {
                self.code.push(from..limit);
                self.faults.push(match fault {
                    CodeFault::Open => Fault::OpenBraces,
                    CodeFault::Backslash => Fault::Escaped {
                        code: from..limit,
                        plain: None,
                    },
                });
                None
            }
        }
    }

    /// The text it is, which for one with a fault is as much as could be read.
    pub(crate) fn read(&self, source: &str) -> QuotedText {
        let mut text = String::with_capacity(self.inside.len());
        let mut code = Vec::with_capacity(self.code.len());
        let mut from = self.inside.start;
        for written in &self.code {
            self.push_words(&source[from..written.start], &mut text);
            let start = text.len();
            text.push_str(&source[written.clone()]);
            code.push(TextCode {
                bytes: start..text.len(),
                code_start: written.start - self.inside.start,
            });
            from = written.end;
        }
        self.push_words(&source[from..self.inside.end], &mut text);
        QuotedText::new(text, code)
    }

    /// Whether its closing quote was found.
    pub(crate) fn is_closed(&self) -> bool {
        self.inside.end < self.end
    }

    /// Where what is between its quotes begins.
    pub(crate) fn inside_start(&self) -> usize {
        self.inside.start
    }

    fn push_words(&self, words: &str, text: &mut String) {
        match self.is_raw {
            true => text.push_str(words),
            false => unescape_into(words, text),
        }
    }
}

/// Appends `written` to `text` with the escapes `\"`, `\\`, `\n`, `\t`, `\r` and `\0` read as the characters they stand for. Any other keeps its backslash.
pub(crate) fn unescape_into(written: &str, text: &mut String) {
    let mut rest = written;
    while let Some(at) = rest.find('\\') {
        text.push_str(&rest[..at]);
        let escaped = rest[at + 1..].chars().next();
        match escaped.and_then(unescaped) {
            Some(held) => text.push(held),
            None => {
                text.push('\\');
                text.extend(escaped);
            }
        }
        rest = &rest[at + 1 + escaped.map_or(0, char::len_utf8)..];
    }
    text.push_str(rest);
}

fn unescaped(escape: char) -> Option<char> {
    Some(match escape {
        '"' | '\\' => escape,
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        _ => return None,
    })
}

/// How a control character is escaped in a string, the reverse of [`unescaped`].
fn control_escape(held: char) -> Option<&'static str> {
    Some(match held {
        '\n' => "\\n",
        '\t' => "\\t",
        '\r' => "\\r",
        '\0' => "\\0",
        _ => return None,
    })
}

struct Closing {
    /// Where the `}` stands.
    at: usize,
    /// Whether a character literal in the code doubles the backslash of its escape, `'\\n'`, which no Rust does.
    doubled: bool,
}

enum CodeFault {
    /// Nothing closes it, or a bracket in it.
    Open,
    /// A backslash stands outside every literal of it.
    Backslash,
}

/// The `}` that ends the Rust which begins at `from` of `source`, past every literal, comment and bracket of its own.
fn closing_brace(source: &str, from: usize) -> Result<Closing, CodeFault> {
    let bytes = source.as_bytes();
    let mut doubled = false;
    let mut expected = Vec::new();
    let mut at = from;
    while at < bytes.len() {
        if let Some(end) = opaque_end(source, at) {
            doubled |= doubles_its_backslash(source, at, end);
            at = end;
            continue;
        }
        match bytes[at] {
            b'\\' => return Err(CodeFault::Backslash),
            b'(' => expected.push(b')'),
            b'[' => expected.push(b']'),
            b'{' => expected.push(b'}'),
            b'}' if expected.is_empty() => return Ok(Closing { at, doubled }),
            close @ (b')' | b']' | b'}') if expected.pop() != Some(close) => {
                return Err(CodeFault::Open);
            }
            _ => {}
        }
        at += 1;
    }
    Err(CodeFault::Open)
}

/// Past the Rust literal or comment that starts at `at`, or `None` where none does.
fn opaque_end(source: &str, at: usize) -> Option<usize> {
    comment_end(source, at, source.len()).or_else(|| literal_end(source, at, source.len()))
}

/// Whether the literal at `start..end` is a character whose escape has its backslash written twice: `'\\n'` for `'\n'`, or `'\\''` for `'\''`.
fn doubles_its_backslash(source: &str, start: usize, end: usize) -> bool {
    let literal = source[start..end].trim_start_matches('b');
    literal.starts_with("'\\\\") && (literal != "'\\\\'" || source[end..].starts_with('\''))
}

/// The Rust that begins at `from` of `source` once the escapes of the string it was written in are read, and where the `}` after it stands. `None` where it is not such code, or stands for what one line of Rust cannot say.
fn plain_code(source: &str, from: usize) -> Option<(usize, String)> {
    let mut code = String::new();
    let mut written_at = Vec::new();
    let mut at = from;
    // Code written so has a backslash before each of its quotes, so the first without one ends its string.
    while let Some(held) = source[at..].chars().next().filter(|&held| held != '"') {
        let start = code.len();
        let escape = source[at + held.len_utf8()..].chars().next();
        match escape.filter(|_| held == '\\').and_then(unescaped) {
            Some(read) => {
                code.push(read);
                written_at.extend(std::iter::repeat_n(at, code.len() - start));
                at += 2;
            }
            None => {
                code.push(held);
                written_at.extend(std::iter::repeat_n(at, code.len() - start));
                at += held.len_utf8();
            }
        }
    }
    let Ok(closing) = closing_brace(&code, 0) else {
        return None;
    };
    let plain = on_one_line(&code[..closing.at])?;
    let read_back = closing_brace(&format!("{plain}}}"), 0).ok()?;
    (read_back.at == plain.len() && !read_back.doubled).then(|| (written_at[closing.at], plain))
}

/// `code` with each control character in it written as its escape where it is in a literal, and as a space elsewhere. `None` where one stands in a raw string, after a backslash or at the end of a line comment, which has no such spelling.
fn on_one_line(code: &str) -> Option<String> {
    let mut plain = String::with_capacity(code.len());
    let mut at = 0;
    while let Some(held) = code[at..].chars().next() {
        if let Some(end) = comment_end(code, at, code.len()) {
            if code[at..].starts_with("//") {
                return None;
            }
            plain.push_str(&code[at..end].replace(|c| control_escape(c).is_some(), " "));
            at = end;
        } else if held == '\''
            && let Some(escape) = code[at + 1..].chars().next().and_then(control_escape)
            && code[at + 2..].starts_with('\'')
        {
            plain.push_str(&format!("'{escape}'"));
            at += 3;
        } else if let Some(end) = literal_end(code, at, code.len()) {
            plain.push_str(&literal_on_one_line(&code[at..end])?);
            at = end;
        } else {
            plain.push(match control_escape(held) {
                Some(_) => ' ',
                None => held,
            });
            at += held.len_utf8();
        }
    }
    Some(plain)
}

fn literal_on_one_line(literal: &str) -> Option<String> {
    let is_raw = literal
        .find(['"', '\''])
        .is_some_and(|quote| literal[..quote].contains('r'));
    let mut plain = String::with_capacity(literal.len());
    let mut after_backslash = false;
    for held in literal.chars() {
        match control_escape(held) {
            Some(_) if is_raw || after_backslash => return None,
            Some(escape) => plain.push_str(escape),
            None => plain.push(held),
        }
        after_backslash = held == '\\' && !after_backslash;
    }
    Some(plain)
}

#[cfg(test)]
#[path = "text.test.rs"]
mod tests;
