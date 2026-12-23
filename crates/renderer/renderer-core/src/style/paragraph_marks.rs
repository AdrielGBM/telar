//! A paragraph's direction said by a mark at its start, for a target whose bidi reads it from the first strong letter.

use std::borrow::Cow;
use std::ops::Range;

use super::ruby::Rewritten;
use super::{CasedText, Span};

impl<'a> CasedText<'a> {
    /// This text with each of its paragraphs, the lines its line breaks end, opened by the character `mark` picks for what the paragraph holds, if it picks one: an invisible mark taking no room, such as a right-to-left mark, that a target shaping each paragraph in the direction of its first strong letter reads first. Its spans keep their words and a press on a mark answers with the start of its paragraph. Borrowed through untouched when `mark` picks none.
    pub fn opened_by(self, mark: impl Fn(&str) -> Option<char>) -> CasedText<'a> {
        let shown: &str = &self.text;
        let mut out = Rewritten::default();
        let mut marked: Vec<(usize, usize)> = Vec::new();
        for (content, whole) in paragraphs(shown) {
            if let Some(mark) = mark(&shown[content.clone()]) {
                out.insert(mark.encode_utf8(&mut [0; 4]), content.start..content.start);
                marked.push((content.start, mark.len_utf8()));
            }
            out.copy(shown, whole);
        }
        if marked.is_empty() {
            return self;
        }
        let moved = |at: usize, before: fn(usize, usize) -> bool| {
            at + marked
                .iter()
                .filter(|&&(mark_at, _)| before(mark_at, at))
                .map(|&(_, len)| len)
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
        let pieces = out
            .pieces
            .into_iter()
            .map(|(rewritten, shown)| (rewritten, self.written(shown)))
            .collect();
        CasedText {
            text: Cow::Owned(out.text),
            spans,
            pieces,
        }
    }
}

/// Each paragraph of `text` as a shaper splits it at `\n`, `\r`, `\r\n` and `\n\r`: what it holds, and that with the line break ending it. Text ending in a line break ends with an empty paragraph.
fn paragraphs(text: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let mut found = Vec::new();
    let mut start = 0;
    while let Some(at) = text[start..].find(['\r', '\n']) {
        let end = start + at;
        let after = &text[end..];
        let ending = match after.starts_with("\r\n") || after.starts_with("\n\r") {
            true => 2,
            false => 1,
        };
        found.push((start..end, start..end + ending));
        start = end + ending;
    }
    found.push((start..text.len(), start..text.len()));
    found
}

#[cfg(test)]
#[path = "paragraph_marks.test.rs"]
mod tests;
