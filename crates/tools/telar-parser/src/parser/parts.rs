//! What each stretch of one line of a view is, for tooling that holds the line and not the tree it parses to.

use std::ops::Range;

use super::header::{HeaderWalk, clause_texts};
use super::view::NodeKind;
use crate::literal::{comment, literal};
use crate::text::WrittenText;

/// What a stretch of a view's line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinePart {
    /// Outside every string: the markup itself, and the Rust of its values.
    Markup,
    /// The words of a string or of a comment, which name nothing.
    Words,
    /// The Rust in the braces of a string, or what a string of Rust has in its own, as `format!` reads.
    Braces,
}

/// The parts of `line` in order, `is_arm` where it is the pattern of a `match` arm. The last one is what whatever is written after the line would be part of, empty where the line ends with a closed string, so the end of half a line says where a cursor is.
pub fn line_parts(line: &str, is_arm: bool) -> Vec<(Range<usize>, LinePart)> {
    let kind = match is_arm {
        true => NodeKind::Let,
        false => NodeKind::of(line.trim_start()),
    };
    let mut parts = Parts {
        line,
        is_element: kind == NodeKind::Element,
        found: Vec::new(),
        reached: LinePart::Markup,
    };
    let texts = match kind {
        NodeKind::Comment => {
            parts.push(0..line.len(), LinePart::Words);
            return parts.found;
        }
        NodeKind::Element => texts_of_an_element(line),
        _ => clause_texts(line),
    };
    let mut from = 0;
    for text in texts {
        parts.rust(from..text.start, LinePart::Markup);
        from = text.end;
        parts.text(text);
    }
    if from < line.len() {
        parts.rust(from..line.len(), LinePart::Markup);
    }
    if parts.found.last().map(|(_, last)| *last) != Some(parts.reached) {
        parts.found.push((line.len()..line.len(), parts.reached));
    }
    parts.found
}

/// The strings of the markup on a line of an element: those outside every bracket, as its content or as the value of a key.
fn texts_of_an_element(line: &str) -> Vec<WrittenText> {
    let mut walk = HeaderWalk::default();
    walk.advance(line);
    walk.texts
}

struct Parts<'a> {
    line: &'a str,
    /// Whether it is an element's, whose `//` outside every brace is part of a value.
    is_element: bool,
    found: Vec<(Range<usize>, LinePart)>,
    /// What the last byte read leaves open.
    reached: LinePart,
}

impl Parts<'_> {
    fn push(&mut self, range: Range<usize>, part: LinePart) {
        self.reached = part;
        if range.is_empty() {
            return;
        }
        match self.found.last_mut() {
            Some((last, held)) if *held == part => last.end = range.end,
            _ => self.found.push((range, part)),
        }
    }

    fn text(&mut self, text: WrittenText) {
        let is_closed = text.is_closed();
        let mut words = text.start;
        for code in &text.code {
            self.push(words..code.start, LinePart::Words);
            words = code.end;
            self.rust(code.clone(), LinePart::Braces);
        }
        let ends_in_code = text.code.last().is_some_and(|code| code.end == text.end);
        if !ends_in_code {
            self.push(words..text.end, LinePart::Words);
        }
        if is_closed {
            self.reached = LinePart::Markup;
        }
    }

    /// A stretch of Rust, `part` but for its literals and its comments.
    fn rust(&mut self, range: Range<usize>, part: LinePart) {
        let line = self.line;
        let has_comments = part == LinePart::Braces || !self.is_element;
        let (mut from, mut at) = (range.start, range.start);
        while let Some(held) = line[at..range.end].chars().next() {
            let passed = literal(line, at, range.end)
                .or_else(|| comment(line, at, range.end).filter(|_| has_comments));
            let Some(passed) = passed else {
                at += held.len_utf8();
                continue;
            };
            self.push(from..at, part);
            self.literal(at..passed.end, passed.is_closed);
            at = passed.end;
            from = at;
            if passed.is_closed {
                self.reached = part;
            }
        }
        if from < range.end || range.is_empty() {
            self.push(from..range.end, part);
        }
    }

    /// A literal of Rust or a comment: words, around what a string has in braces.
    fn literal(&mut self, range: Range<usize>, is_closed: bool) {
        let line = self.line;
        let mut words = range.start;
        let mut at = range.start;
        let has_braces = !line[range.clone()].starts_with(['/', '\'']);
        while let Some(found) = line[at..range.end].find('{').filter(|_| has_braces) {
            let open = at + found + 1;
            let inside = &line[open..range.end];
            if inside.starts_with('{') {
                at = open + 1;
                continue;
            }
            let close = match inside.find('}') {
                Some(close) => open + close,
                None if is_closed => break,
                None => range.end,
            };
            self.push(words..open, LinePart::Words);
            self.push(open..close, LinePart::Braces);
            if close == range.end {
                return;
            }
            words = close;
            at = close;
        }
        self.push(words..range.end, LinePart::Words);
    }
}

#[cfg(test)]
#[path = "parts.test.rs"]
mod tests;
