//! The arithmetic an editor does on its text and nothing else: grapheme cluster boundaries, where a move by word lands, the word or line a press lands in, and how much of it a run of presses takes.

use std::ops::Range;

use platform_core::PressCount;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// The grapheme cluster boundary at or before byte `at`, within `text`: where a caret may stand.
pub(crate) fn floor_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    match cursor.is_boundary(text, 0) {
        Ok(true) => at,
        _ => cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0),
    }
}

/// The grapheme cluster boundary at or after byte `at`: where the caret stands after an edit that ends there, past what joined the text before it into one cluster.
pub(crate) fn ceil_boundary(text: &str, at: usize) -> usize {
    match floor_boundary(text, at) {
        stand if stand >= at => stand,
        inside => next_boundary(text, inside),
    }
}

/// The grapheme cluster boundary strictly before byte `at`, or 0: one press of Left or Backspace, which takes a flag, an emoji joined from several, or a letter with its marks whole.
pub(crate) fn prev_boundary(text: &str, at: usize) -> usize {
    let at = floor_boundary(text, at);
    GraphemeCursor::new(at, text.len(), true)
        .prev_boundary(text, 0)
        .ok()
        .flatten()
        .unwrap_or(0)
}

/// The grapheme cluster boundary strictly after byte `at`, or the end: one press of Right or Delete.
pub(crate) fn next_boundary(text: &str, at: usize) -> usize {
    let at = floor_boundary(text, at);
    GraphemeCursor::new(at, text.len(), true)
        .next_boundary(text, 0)
        .ok()
        .flatten()
        .unwrap_or(text.len())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Word,
    Space,
    Break,
    Mark,
}

/// The kind of a grapheme cluster, which its first character decides: a letter with its marks is a letter.
fn class(cluster: &str) -> Class {
    match cluster.chars().next() {
        Some('\n') | None => Class::Break,
        Some(c) if c.is_whitespace() => Class::Space,
        Some(c) if c.is_alphanumeric() || c == '_' => Class::Word,
        Some(_) => Class::Mark,
    }
}

/// What a double-click on the cluster starting at byte `under` selects: the word it is in, as Unicode word boundaries draw it (`1.25`, `1,000`, `don't` and `y_se` whole), or else the run of spaces or of punctuation it is in. A press past the end of a line takes what is before it.
pub(crate) fn word_at(text: &str, under: usize) -> Range<usize> {
    let mut at = floor_boundary(text, under);
    let starts_a_break = text[at..].starts_with('\n') || at == text.len();
    if starts_a_break {
        let before = prev_boundary(text, at);
        if before == at || text[before..at].starts_with('\n') {
            return at..at;
        }
        at = before;
    }
    let kind = text[at..]
        .graphemes(true)
        .next()
        .map_or(Class::Break, class);
    if kind == Class::Word {
        return word_bound_at(text, at);
    }
    let start = text[..at]
        .grapheme_indices(true)
        .rev()
        .take_while(|(_, cluster)| class(cluster) == kind)
        .last()
        .map_or(at, |(i, _)| i);
    let end = text[at..]
        .grapheme_indices(true)
        .find(|(_, cluster)| class(cluster) != kind)
        .map_or(text.len(), |(i, _)| at + i);
    start..end
}

/// Whether a segment between Unicode word boundaries is a word, holding a letter or a digit, rather than a run of spaces, a line break or punctuation.
fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

/// Where a move by word back from byte `at` lands: the start of the word `at` is inside or after, past the spaces, line breaks and punctuation between, or the start of the text with no word before.
pub(crate) fn prev_word_start(text: &str, at: usize) -> usize {
    let at = floor_boundary(text, at);
    text.split_word_bound_indices()
        .rev()
        .find(|(start, segment)| *start < at && is_word(segment))
        .map_or(0, |(start, _)| floor_boundary(text, start))
}

/// Where a move by word on from byte `at` lands: the end of the word `at` is inside or before, past the spaces, line breaks and punctuation between, or the end of the text with no word after.
pub(crate) fn next_word_end(text: &str, at: usize) -> usize {
    let at = floor_boundary(text, at);
    text.split_word_bound_indices()
        .find(|(start, segment)| start + segment.len() > at && is_word(segment))
        .map_or(text.len(), |(start, segment)| {
            floor_boundary(text, start + segment.len())
        })
}

/// The segment between Unicode word boundaries that holds byte `at`.
fn word_bound_at(text: &str, at: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .map(|(start, word)| start..start + word.len())
        .find(|word| word.contains(&at))
        .unwrap_or(at..at)
}

/// The line between the `\n`s around byte `under`, without them: what a triple-click selects in an editor of several lines.
pub(crate) fn line_at(text: &str, under: usize) -> Range<usize> {
    let at = floor_boundary(text, under);
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// How a press extends what it selected as the pointer is dragged on: by grapheme clusters, by words or by lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Granularity {
    Cluster,
    Word,
    Line,
}

impl Granularity {
    /// What the press that is the `count`th in a row on the box takes: one positions, two take a word, three a line, and a fourth starts over.
    pub(crate) fn of_presses(count: PressCount) -> Self {
        match (count.get() - 1) % 3 {
            0 => Self::Cluster,
            1 => Self::Word,
            _ => Self::Line,
        }
    }
}

#[cfg(test)]
#[path = "text_edit.test.rs"]
mod tests;
