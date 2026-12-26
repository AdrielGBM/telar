//! Emphasis beside Chinese, Japanese and Korean words, which are written with no space around it.
//!
//! CommonMark reads `**「重要」**です` as asterisks: a mark between punctuation and a letter only opens emphasis, or only closes it, by which of the two comes first, which holds where a space parts words. Between two of punctuation it does either, so a divider, punctuation the text does not have, is written between such a mark and the letter before the text is read, and taken out after.

use std::borrow::Cow;
use std::ops::Range;

/// What may be a divider: old word dividers, which nothing in Markdown gives a meaning to, of which the first the text does not have is taken.
pub(super) const DIVIDERS: [char; 5] = ['\u{2E31}', '\u{2E33}', '\u{2E34}', '\u{2E2A}', '\u{2E2B}'];

/// A text with dividers beside its emphasis, and what takes them out again.
pub(super) struct Divided<'a> {
    pub(super) text: Cow<'a, str>,
    divider: char,
    /// Where each divider stands in `text`.
    at: Vec<usize>,
}

impl<'a> Divided<'a> {
    pub(super) fn of(source: &'a str) -> Self {
        let as_written = Self {
            text: Cow::Borrowed(source),
            divider: DIVIDERS[0],
            at: Vec::new(),
        };
        let places = places(source);
        let unused = |divider: &char| !source.contains(*divider);
        let Some(divider) = DIVIDERS
            .into_iter()
            .find(unused)
            .filter(|_| !places.is_empty())
        else {
            return as_written;
        };
        let mut text = String::with_capacity(source.len() + places.len() * divider.len_utf8());
        let mut at = Vec::with_capacity(places.len());
        let mut from = 0;
        for place in places {
            text.push_str(&source[from..place]);
            at.push(text.len());
            text.push(divider);
            from = place;
        }
        text.push_str(&source[from..]);
        Self {
            text: Cow::Owned(text),
            divider,
            at,
        }
    }

    /// `range` of the divided text, in the text as it was written.
    pub(super) fn as_written(&self, range: Range<usize>) -> Range<usize> {
        let place = |place: usize| {
            let before = self.at.partition_point(|&divider| divider < place);
            place - before * self.divider.len_utf8()
        };
        place(range.start)..place(range.end)
    }

    /// `words` read from the divided text, without its dividers.
    pub(super) fn undivided<'w>(&self, words: &'w str) -> Cow<'w, str> {
        match !self.at.is_empty() && words.contains(self.divider) {
            true => Cow::Owned(words.replace(self.divider, "")),
            false => Cow::Borrowed(words),
        }
    }
}

/// Where a run of marks in `source` meets an East Asian letter, when punctuation stands on its other side.
fn places(source: &str) -> Vec<usize> {
    let mut places = Vec::new();
    let mut rest = 0;
    while let Some(found) = source[rest..].find(['*', '~']) {
        let from = rest + found;
        let mark = source.as_bytes()[from];
        let length = source.as_bytes()[from..]
            .iter()
            .take_while(|&&byte| byte == mark)
            .count();
        let to = from + length;
        rest = to;
        let (before, after) = (
            source[..from].chars().next_back(),
            source[to..].chars().next(),
        );
        let (Some(before), Some(after)) = (before, after) else {
            continue;
        };
        if is_east_asian_letter(before) && is_punctuation(after) {
            places.push(from);
        } else if is_punctuation(before) && is_east_asian_letter(after) {
            places.push(to);
        }
    }
    places
}

fn is_east_asian_letter(letter: char) -> bool {
    is_east_asian(letter) && letter.is_alphanumeric()
}

/// Whether `letter` belongs to Chinese, Japanese or Korean writing, its punctuation and its wide forms included.
pub(super) fn is_east_asian(letter: char) -> bool {
    matches!(letter,
        '\u{1100}'..='\u{11FF}'
        | '\u{2E80}'..='\u{A4CF}'
        | '\u{A960}'..='\u{A97F}'
        | '\u{AC00}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FE30}'..='\u{FE4F}'
        | '\u{FF00}'..='\u{FFEF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// Whether `letter` is a mark of punctuation or a symbol, and not one that joins the letter before it.
fn is_punctuation(letter: char) -> bool {
    let joins = matches!(letter,
        '\u{300}'..='\u{36F}'
        | '\u{200B}'..='\u{200F}'
        | '\u{20D0}'..='\u{20FF}'
        | '\u{302A}'..='\u{302F}'
        | '\u{3099}'..='\u{309A}'
        | '\u{FE00}'..='\u{FE0F}'
        | '\u{E0100}'..='\u{E01EF}');
    !letter.is_alphanumeric() && !letter.is_whitespace() && !letter.is_control() && !joins
}

#[cfg(test)]
#[path = "emphasis.test.rs"]
mod tests;
