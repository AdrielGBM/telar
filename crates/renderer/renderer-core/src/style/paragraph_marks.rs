//! Marks taking no room, written into a paragraph for the target that shapes it: at its start, to say its direction to a bidi that reads it from the first strong letter, and between two letters, to have them shaped apart.

use std::borrow::Cow;
use std::ops::Range;

use super::ruby::Rewritten;
use super::{CasedText, Span};

impl<'a> CasedText<'a> {
    /// This text with each of its paragraphs, the lines its line breaks end, opened by the character `mark` picks for what the paragraph holds, if it picks one: an invisible mark taking no room, such as a right-to-left mark, that a target shaping each paragraph in the direction of its first strong letter reads first. Its spans keep their words and a press on a mark answers with the start of its paragraph. Borrowed through untouched when `mark` picks none.
    pub fn opened_by(self, mark: impl Fn(&str) -> Option<char>) -> CasedText<'a> {
        let shown: &str = &self.text;
        let marks: Vec<(usize, String)> = paragraphs(shown)
            .into_iter()
            .filter_map(|paragraph| Some((paragraph.start, mark(&shown[paragraph])?.to_string())))
            .collect();
        self.marked(&marks)
    }

    /// This text with `mark`, characters taking no room, written at each byte of `at`, in order: what a target puts between two letters to have them shaped apart. A press on a mark answers with the byte it stands at, and one between two spans is in neither. Borrowed through untouched when there is no place to write it.
    pub fn parted_by(self, mark: &str, at: &[usize]) -> CasedText<'a> {
        let marks: Vec<(usize, &str)> = at.iter().map(|&at| (at, mark)).collect();
        self.marked(&marks)
    }

    fn marked(self, marks: &[(usize, impl AsRef<str>)]) -> CasedText<'a> {
        if marks.is_empty() {
            return self;
        }
        let shown: &str = &self.text;
        let mut out = Rewritten::default();
        let mut copied = 0;
        for (at, mark) in marks {
            if copied < *at {
                out.copy(shown, copied..*at);
            }
            out.insert(mark.as_ref(), *at..*at);
            copied = *at;
        }
        if copied < shown.len() {
            out.copy(shown, copied..shown.len());
        }
        let moved = |at: usize, before: fn(usize, usize) -> bool| {
            at + marks
                .iter()
                .filter(|(mark_at, _)| before(*mark_at, at))
                .map(|(_, mark)| mark.as_ref().len())
                .sum::<usize>()
        };
        let spans = self.spans.as_deref().map(|spans| {
            Cow::Owned(
                spans
                    .iter()
                    .map(|span| Span {
                        range: moved(span.range.start as usize, |mark, at| mark <= at) as u32
                            ..moved(span.range.end as usize, |mark, at| mark < at) as u32,
                        ..span.clone()
                    })
                    .collect(),
            )
        });
        let pieces = self.pieces_through(out.pieces);
        CasedText {
            text: Cow::Owned(out.text),
            spans,
            pieces,
        }
    }
}

/// What each paragraph of `text` holds, as a shaper splits it at `\n`, `\r`, `\r\n` and `\n\r`. Text ending in a line break ends with an empty paragraph.
fn paragraphs(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = 0;
    while let Some(at) = text[start..].find(['\r', '\n']) {
        let end = start + at;
        let after = &text[end..];
        let ending = match after.starts_with("\r\n") || after.starts_with("\n\r") {
            true => 2,
            false => 1,
        };
        found.push(start..end);
        start = end + ending;
    }
    found.push(start..text.len());
    found
}

#[cfg(test)]
#[path = "paragraph_marks.test.rs"]
mod tests;
