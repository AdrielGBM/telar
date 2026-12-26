use std::ops::Range;

use crate::literal::literal_end;

/// A header line cut at its spaces, those inside a literal or a bracket left in the token they are in.
pub(super) struct Tokens<'a> {
    source: &'a str,
    spans: Vec<Range<usize>>,
}

impl<'a> Tokens<'a> {
    pub(super) fn of(source: &'a str) -> Self {
        let bytes = source.as_bytes();
        let mut spans = Vec::new();
        let mut start = None;
        let mut depth = 0u32;
        let mut at = 0;
        while at < bytes.len() {
            if depth == 0 && bytes[at].is_ascii_whitespace() {
                if let Some(start) = start.take() {
                    spans.push(start..at);
                }
                at += 1;
            } else {
                start.get_or_insert(at);
                if let Some(end) = literal_end(source, at, bytes.len()) {
                    at = end;
                    continue;
                }
                match bytes[at] {
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                at += 1;
            }
        }
        if let Some(start) = start {
            spans.push(start..bytes.len());
        }
        Self { source, spans }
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
