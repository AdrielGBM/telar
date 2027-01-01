use std::ops::Range;

use crate::literal::{comment, comment_end, literal, literal_end};
use crate::text::{Braces, WrittenText, read_text, text_starts};

/// How many brackets are open after `byte`, where `depth` were before it. One that closes nothing is passed over.
fn depth_after(byte: u8, depth: usize) -> usize {
    match byte {
        b'(' | b'[' | b'{' => depth + 1,
        b')' | b']' | b'}' => depth.saturating_sub(1),
        _ => depth,
    }
}

/// Past the literal that starts at `at`, or the comment where a bracket is open around it: outside every one the slashes of a bare value are its own.
fn opaque_end(source: &str, at: usize, depth: usize) -> Option<usize> {
    literal_end(source, at, source.len())
        .or_else(|| comment_end(source, at, source.len()).filter(|_| depth > 0))
}

/// Whether a string of the markup starts at `at` of a header as the value of a key, `label:"…"`.
fn is_value_text(source: &str, at: usize) -> bool {
    let is_key = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text_starts(source, at)
        && source[..at].strip_suffix(':').is_some_and(|before| {
            let around = before.trim_end_matches(is_key);
            around.len() < before.len()
                && (around.is_empty() || around.ends_with(char::is_whitespace))
        })
}

/// The strings of the markup a control-flow line gives its clauses, `copies:"…"`.
pub(crate) fn clause_texts(line: &str) -> Vec<WrittenText> {
    Tokens::of(line).texts
}

/// An element's header read as its lines are joined, each of its strings, literals and comments passed over whole.
#[derive(Default)]
pub(super) struct HeaderWalk {
    at: usize,
    depth: usize,
    /// The strings of the markup read so far.
    pub(super) texts: Vec<WrittenText>,
}

impl HeaderWalk {
    /// Reads on to the end of `header`, which is what was read with a line more.
    pub(super) fn advance(&mut self, header: &str) {
        while self.at < header.len() {
            if self.depth == 0
                && self.text_may_start(header)
                && let Some(text) = read_text(header, self.at, header.len(), Braces::Code)
            {
                self.at = text.end;
                self.texts.push(text);
                continue;
            }
            let passed = literal(header, self.at, header.len())
                .or_else(|| comment(header, self.at, header.len()).filter(|_| self.depth > 0));
            match passed {
                // Left for the next line to close, which the bracket open around it carries the header onto.
                Some(passed) if !passed.is_closed && self.depth > 0 => return,
                Some(passed) => self.at = passed.end,
                None => {
                    self.depth = depth_after(header.as_bytes()[self.at], self.depth);
                    self.at += header[self.at..].chars().next().map_or(1, char::len_utf8);
                }
            }
        }
    }

    /// Whether a value's brackets are still open.
    pub(super) fn is_open(&self) -> bool {
        self.depth > 0
    }

    fn text_may_start(&self, header: &str) -> bool {
        let before = &header[..self.at];
        before.is_empty()
            || before.ends_with(char::is_whitespace)
            || self.texts.last().is_some_and(|text| text.end == self.at)
            || is_value_text(header, self.at)
    }
}

/// The first whitespace outside every literal and bracket at or after `from`, or the end of `source`: where a value starting at `from` ends.
pub(super) fn value_end(source: &str, from: usize) -> usize {
    token_end(source, from, None)
}

/// [`value_end`], past each string of the markup too where there is a `texts` to put them in.
fn token_end(source: &str, from: usize, mut texts: Option<&mut Vec<WrittenText>>) -> usize {
    let mut depth = 0;
    let mut at = from;
    while let Some(held) = source[at..].chars().next() {
        if depth == 0
            && let Some(texts) = &mut texts
            && is_value_text(source, at)
            && let Some(text) = read_text(source, at, source.len(), Braces::Code)
        {
            at = text.end;
            texts.push(text);
        } else if let Some(end) = opaque_end(source, at, depth) {
            at = end;
        } else if depth == 0 && held.is_whitespace() {
            return at;
        } else {
            depth = depth_after(source.as_bytes()[at], depth);
            at += held.len_utf8();
        }
    }
    source.len()
}

/// Where the `)` stands that closes the `(` at `open`, those in a literal or a comment passed over, or `None` where none does.
pub(super) fn closing_paren(source: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut at = open;
    while at < source.len() {
        if let Some(end) = opaque_end(source, at, depth) {
            at = end;
            continue;
        }
        match source.as_bytes()[at] {
            b'(' => depth += 1,
            b')' if depth == 1 => return Some(at),
            b')' => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    None
}

/// A control-flow line cut at its spaces, those inside a literal, a bracket or the string of a clause left in the token they are in.
pub(super) struct Tokens<'a> {
    source: &'a str,
    spans: Vec<Range<usize>>,
    texts: Vec<WrittenText>,
}

impl<'a> Tokens<'a> {
    pub(super) fn of(source: &'a str) -> Self {
        let mut spans = Vec::new();
        let mut texts = Vec::new();
        let mut at = 0;
        loop {
            at += source[at..].len() - source[at..].trim_start().len();
            if at == source.len() {
                break;
            }
            let end = token_end(source, at, Some(&mut texts));
            spans.push(at..end);
            at = end;
        }
        Self {
            source,
            spans,
            texts,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.spans.len()
    }

    pub(super) fn get(&self, index: usize) -> &'a str {
        &self.source[self.spans[index].clone()]
    }

    pub(super) fn span(&self, index: usize) -> Range<usize> {
        self.spans[index].clone()
    }

    pub(super) fn position(&self, within: Range<usize>, keyword: &str) -> Option<usize> {
        within.into_iter().find(|&i| self.get(i) == keyword)
    }

    pub(super) fn slice(&self, tokens: Range<usize>) -> &'a str {
        &self.source[self.spans[tokens.start].start..self.spans[tokens.end - 1].end]
    }
}

/// The parts of `list` between its commas outside every literal, bracket and type argument list, each with where it begins, trimmed; one left empty by a last comma is left out.
pub(super) fn comma_separated(list: &str) -> Vec<(usize, &str)> {
    let bytes = list.as_bytes();
    let mut parts = Vec::new();
    let (mut from, mut at, mut depth) = (0, 0, 0i32);
    while at < bytes.len() {
        if let Some(end) = literal_end(list, at, bytes.len()) {
            at = end;
            continue;
        }
        match bytes[at] {
            b'(' | b'[' | b'{' | b'<' => depth += 1,
            b'>' if at > 0 && bytes[at - 1] == b'-' => {}
            b')' | b']' | b'}' | b'>' => depth -= 1,
            b',' if depth == 0 => {
                parts.push((from, &list[from..at]));
                from = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    parts.push((from, &list[from..]));
    if parts.last().is_some_and(|(_, last)| last.trim().is_empty()) {
        parts.pop();
    }
    parts
        .into_iter()
        .map(|(from, part)| (from + part.len() - part.trim_start().len(), part.trim()))
        .collect()
}

/// Where `needle` first stands in `source` outside every literal and bracket.
pub(super) fn top_level_position(source: &str, needle: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut at = 0;
    while at < bytes.len() {
        if let Some(end) = literal_end(source, at, bytes.len()) {
            at = end;
            continue;
        }
        match bytes[at] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ if depth == 0 && bytes[at..].starts_with(needle.as_bytes()) => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}
