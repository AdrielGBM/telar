use semantics_core::Destination;

use super::*;
use crate::Declared;

fn to(address: &str) -> Destination {
    Destination::external(address).unwrap()
}

fn link(range: Range<u32>, address: &str) -> Span {
    Span::new(range, Declared::default()).linking_to(to(address))
}

fn words(spans: &[Span]) -> Vec<(usize, Range<usize>)> {
    links_among(spans)
        .map(|link| (link.run, link.words))
        .collect()
}

#[test]
fn touching_spans_with_one_destination_are_one_link_named_by_its_first() {
    let bold = Span::new(0..4, Declared::default().with_font_weight(700));
    let spans = [
        bold,
        link(4..8, "https://a.test"),
        link(8..12, "https://a.test"),
        link(12..13, "https://a.test"),
    ];

    assert_eq!(words(&spans), [(1, 4..13)]);
    assert_eq!(links_among(&spans).next().unwrap().spans.len(), 3);
}

#[test]
fn links_to_different_places_or_with_something_between_them_are_kept_apart() {
    let spans = [
        link(0..4, "https://a.test"),
        link(4..8, "https://b.test"),
        link(9..12, "https://b.test"),
        Span::new(12..15, Declared::default()).holding(Default::default()),
        link(15..18, "https://b.test"),
    ];

    assert_eq!(
        words(&spans),
        [(0, 0..4), (1, 4..8), (2, 9..12), (4, 15..18)]
    );
}

#[test]
fn a_span_with_no_words_neither_is_a_link_nor_parts_one() {
    let spans = [
        link(0..0, "https://b.test"),
        link(0..4, "https://a.test"),
        link(4..4, "https://b.test"),
        Span::new(4..4, Declared::default()),
        link(4..8, "https://a.test"),
    ];

    assert_eq!(words(&spans), [(1, 0..8)]);
}

#[test]
fn a_byte_of_any_of_its_spans_finds_the_link() {
    let spans = [link(2..4, "https://a.test"), link(4..8, "https://a.test")];

    let found = |index| link_at(&spans, index).map(|link| link.run);

    assert_eq!(
        [found(1), found(2), found(7), found(8)],
        [None, Some(0), Some(0), None]
    );
}
