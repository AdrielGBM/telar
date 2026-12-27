use super::*;

use crate::{Color, Declared, TextCase, TextStyle, case_text};

const MARK: char = '\u{200F}';

fn every_paragraph(_: &str) -> Option<char> {
    Some(MARK)
}

#[test]
fn a_text_no_paragraph_of_which_asks_for_a_mark_is_borrowed_untouched() {
    let opened = CasedText::as_written("one\ntwo", None).opened_by(|_| None);
    assert!(matches!(opened.text, Cow::Borrowed("one\ntwo")));
}

#[test]
fn each_paragraph_is_opened_by_its_mark_the_empty_one_after_a_last_line_break_too() {
    let opened = CasedText::as_written("one\r\ntwo\n", None).opened_by(every_paragraph);
    assert_eq!(opened.text, "\u{200F}one\r\n\u{200F}two\n\u{200F}");
}

#[test]
fn only_the_paragraphs_the_mark_is_picked_for_are_opened() {
    let opened = CasedText::as_written("abc\nאב", None)
        .opened_by(|paragraph| paragraph.starts_with('a').then_some(MARK));
    assert_eq!(opened.text, "\u{200F}abc\nאב");
}

#[test]
fn a_letter_answers_with_the_byte_it_was_written_at_and_a_mark_with_its_paragraph_s_start() {
    let opened = CasedText::as_written("ab\ncd", None).opened_by(every_paragraph);
    let shown: &str = &opened.text;
    assert_eq!(opened.source_index(shown.find('c').unwrap()), 3);
    assert_eq!(opened.source_index(shown.find('a').unwrap()), 0);
    assert_eq!(opened.source_index(shown.rfind(MARK).unwrap()), 3);
    assert_eq!(opened.source_index(0), 0);
}

#[test]
fn a_span_keeps_its_words_a_mark_before_it_staying_outside_it() {
    let spans = [
        Span::new(0..2, Declared::default()),
        Span::new(3..5, Declared::default()),
    ];
    let opened = CasedText::as_written("ab\ncd", Some(&spans)).opened_by(every_paragraph);
    let shown: &str = &opened.text;
    let words: Vec<&str> = opened
        .spans
        .as_deref()
        .unwrap()
        .iter()
        .map(|span| &shown[span.range.start as usize..span.range.end as usize])
        .collect();
    assert_eq!(words, vec!["ab", "cd"]);
}

#[test]
fn a_recased_paragraph_still_answers_in_the_bytes_it_was_written_in() {
    let style = TextStyle::new(10.0, Color::BLACK).with_text_case(TextCase::Upper);
    let opened = case_text("straße\nx", None, &style).opened_by(every_paragraph);
    let shown: &str = &opened.text;
    assert_eq!(
        opened.source_index(shown.find('X').unwrap()),
        "straße\n".len()
    );
}

#[test]
fn a_mark_between_two_spans_is_in_neither_and_answers_with_the_letter_after_it() {
    let spans = [
        Span::new(0..2, Declared::default()),
        Span::new(2..4, Declared::default()),
    ];
    let parted = CasedText::as_written("abcd", Some(&spans)).parted_by("\u{200E}", &[2]);
    let shown: &str = &parted.text;
    assert_eq!(shown, "ab\u{200E}cd");
    let words: Vec<&str> = parted
        .spans
        .as_deref()
        .unwrap()
        .iter()
        .map(|span| &shown[span.range.start as usize..span.range.end as usize])
        .collect();
    assert_eq!(words, vec!["ab", "cd"]);
    assert_eq!(parted.source_index(2), 2);
    assert_eq!(parted.source_index(shown.find('c').unwrap()), 2);
}

#[test]
fn a_letter_answers_with_its_own_byte_through_one_mark_written_over_another() {
    let marked = CasedText::as_written("abcd", None)
        .opened_by(every_paragraph)
        .parted_by("\u{200E}", &[MARK.len_utf8() + 2]);
    let shown: &str = &marked.text;
    assert_eq!(shown, "\u{200F}ab\u{200E}cd");
    let answers: Vec<usize> = ['a', 'b', 'c', 'd']
        .iter()
        .map(|&letter| marked.source_index(shown.find(letter).unwrap()))
        .collect();
    assert_eq!(answers, vec![0, 1, 2, 3]);
}
