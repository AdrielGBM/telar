//! Fuzzy matching: whether a query's characters appear in a text in order, how well, and where.

use std::ops::Range;

use crate::shared::letters::{Letter, Likeness, letters};

const MATCH: i32 = 16;
const CONSECUTIVE: i32 = 8;
const ANOTHER_LETTER: i32 = -MATCH;
const AT_START: i32 = 12;
const AFTER_SEPARATOR: i32 = 10;
const AT_CAPITAL: i32 = 9;
const LEADING_GAP: i32 = -1;
const INNER_GAP: i32 = -1;

/// How well a query matched a text, and the byte ranges of the text it matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// Higher is a better match. Only comparable between matches of the same query.
    pub score: i32,
    /// Where the query landed in the text, runs of neighboring characters merged into one range.
    pub ranges: Vec<Range<usize>>,
}

/// Matches `query` against `text`, ignoring case, diacritics and the query's whitespace, which only separates the words someone typed.
///
/// Every character of the query has to appear in the text in order. Among the ways it can, the one kept is the one a person means: runs of consecutive characters, characters that start the text or a word in it, and as little skipped text as possible. An empty query matches everything equally.
///
/// A letter the language in force ([`telar::use_locale`], read reactively) counts as one of its own, as Spanish does "ñ", is still found by the plain one and finds it, scored under a text that has the letter typed.
pub fn fuzzy_match(query: &str, text: &str) -> Option<FuzzyMatch> {
    let needle: Vec<Letter> = letters(query)
        .into_iter()
        .filter(|letter| !letter.is_whitespace())
        .collect();
    if needle.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            ranges: Vec::new(),
        });
    }
    let hay = letters(text);
    if needle.len() > hay.len() {
        return None;
    }
    let bonus: Vec<i32> = (0..hay.len()).map(|j| bonus_at(text, &hay, j)).collect();
    let gained = |i: usize, j: usize| {
        let matched: &Letter = &needle[i];
        matched.likeness(&hay[j]).map(|likeness| {
            let letter = match likeness {
                Likeness::Same => 0,
                Likeness::Alike => ANOTHER_LETTER,
            };
            MATCH + letter + bonus[j]
        })
    };

    let (m, n) = (needle.len(), hay.len());
    let mut best: Vec<Vec<Option<i32>>> = vec![vec![None; n]; m];
    for i in 0..m {
        let mut carried: Option<i32> = None;
        for j in 0..n {
            if i > 0 && j > 0 {
                carried = max_opt(carried.map(|s| s + INNER_GAP), best[i - 1][j - 1]);
            }
            let Some(gained) = gained(i, j) else {
                continue;
            };
            let reached = if i == 0 {
                Some(LEADING_GAP * j as i32)
            } else {
                let consecutive = (j > 0)
                    .then(|| best[i - 1][j - 1].map(|s| s + CONSECUTIVE))
                    .flatten();
                max_opt(consecutive, carried)
            };
            best[i][j] = reached.map(|s| s + gained);
        }
    }

    let (mut j, score) = best[m - 1]
        .iter()
        .enumerate()
        .filter_map(|(j, s)| s.map(|s| (j, s)))
        .max_by_key(|&(j, s)| (s, std::cmp::Reverse(j)))?;
    let mut matched = vec![j];
    for i in (1..m).rev() {
        let here = best[i][j].expect("a matched position has a score");
        let gained = gained(i, j).expect("a matched position matches");
        let previous =
            if j > 0 && best[i - 1][j - 1].map(|s| s + CONSECUTIVE + gained) == Some(here) {
                j - 1
            } else {
                (0..j.saturating_sub(1))
                    .rev()
                    .find(|&k| {
                        best[i - 1][k].map(|s| s + INNER_GAP * (j - k - 1) as i32 + gained)
                            == Some(here)
                    })
                    .expect("a matched position was reached from one before it")
            };
        matched.push(previous);
        j = previous;
    }
    matched.reverse();
    Some(FuzzyMatch {
        score,
        ranges: byte_ranges(&hay, &matched),
    })
}

fn max_opt(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

fn is_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '/' | '-' | '_' | '.' | ':' | '\\' | '(' | '[')
}

fn bonus_at(text: &str, hay: &[Letter], j: usize) -> i32 {
    let written = |j: usize| text[hay[j].at.start..].chars().next();
    let (Some(current), Some(before)) = (written(j), j.checked_sub(1).and_then(written)) else {
        return AT_START;
    };
    if is_separator(before) {
        AFTER_SEPARATOR
    } else if before.is_lowercase() && current.is_uppercase() {
        AT_CAPITAL
    } else {
        0
    }
}

/// The matched characters as byte ranges of the text, runs of neighbors merged into one.
fn byte_ranges(hay: &[Letter], matched: &[usize]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for &j in matched {
        let at = hay[j].at.clone();
        match ranges.last_mut() {
            Some(last) if last.end >= at.start => last.end = at.end,
            _ => ranges.push(at),
        }
    }
    ranges
}

#[cfg(test)]
#[path = "fuzzy.test.rs"]
mod tests;
