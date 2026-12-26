//! The links among a paragraph's words, which its spans say between them.

use std::ops::Range;

use semantics_core::Destination;

use super::Span;

/// One link among a paragraph's words: a span that links, and those that go on from it to the same destination, as a link whose words are not all styled alike is written.
#[derive(Clone, Debug, PartialEq)]
pub struct SpanLink<'a> {
    /// Its first span's index among the spans, which names it.
    pub run: usize,
    /// The spans it is written as.
    pub spans: &'a [Span],
    /// Where it goes.
    pub destination: &'a Destination,
    /// The bytes of the paragraph's text its words take.
    pub words: Range<usize>,
}

/// Every link among `spans`, in reading order. Spans that touch and go to the same destination are one link; another destination, or anything set between them, a space or a box, starts another. A span with no words says nothing.
pub fn links_among(spans: &[Span]) -> impl Iterator<Item = SpanLink<'_>> {
    let mut next = 0;
    std::iter::from_fn(move || {
        let (run, destination) =
            (next..spans.len()).find_map(|run| Some((run, goes_to(&spans[run])?)))?;
        let mut words = spans[run].range.clone();
        next = run + 1;
        for (at, span) in spans.iter().enumerate().skip(next) {
            if span.range.is_empty() {
                continue;
            }
            if span.range.start > words.end || goes_to(span) != Some(destination) {
                break;
            }
            words.end = words.end.max(span.range.end);
            next = at + 1;
        }
        Some(SpanLink {
            run,
            spans: &spans[run..next],
            destination,
            words: words.start as usize..words.end as usize,
        })
    })
}

/// The link among `spans` whose words hold byte `index` of the paragraph's text.
pub fn link_at(spans: &[Span], index: usize) -> Option<SpanLink<'_>> {
    links_among(spans).find(|link| link.words.contains(&index))
}

fn goes_to(span: &Span) -> Option<&Destination> {
    let has_words = !span.range.is_empty() && span.inline.is_none();
    span.link.as_ref().filter(|_| has_words)
}

#[cfg(test)]
#[path = "links.test.rs"]
mod tests;
