use super::super::tests::parse;
use super::super::{BlockKind, Marks};

/// The words of `source`, each run that is strong or struck through between brackets.
fn stressed(source: &str) -> String {
    let blocks = parse(source);
    let BlockKind::Words(words) = &blocks[0].kind else {
        panic!("a paragraph: {blocks:?}");
    };
    let runs = words.runs.iter().map(|run| {
        let text = &words.text[run.range.clone()];
        match run.marks == Marks::default() {
            true => text.to_string(),
            false => format!("[{text}]"),
        }
    });
    runs.collect()
}

#[test]
fn emphasis_ends_at_punctuation_right_before_a_word_with_no_space() {
    assert_eq!(stressed("**「重要」**です"), "[「重要」]です");
    assert_eq!(stressed("请**注意：**关门"), "请[注意：]关门");
    assert_eq!(
        stressed("이것은 **\"강조\"**입니다"),
        "이것은 [\"강조\"]입니다"
    );
    assert_eq!(stressed("~~（旧）~~新しい"), "[（旧）]新しい");
}

#[test]
fn emphasis_starts_at_punctuation_right_after_a_word_with_no_space() {
    assert_eq!(stressed("これは**「重要」**"), "これは[「重要」]");
    assert_eq!(stressed("これは**「重要」**です"), "これは[「重要」]です");
}

#[test]
fn emphasis_that_was_already_read_beside_these_words_still_is() {
    assert_eq!(stressed("「a」**で**「b」"), "「a」[で]「b」");
    assert_eq!(stressed("**「a」が**「b」"), "[「a」が]「b」");
    assert_eq!(stressed("**重要**です"), "[重要]です");
}

#[test]
fn marks_that_are_no_emphasis_are_left_as_they_are_written() {
    assert_eq!(stressed("3 * 4「×」* 5"), "3 * 4「×」* 5");
    assert_eq!(stressed("`が**「`"), "[が**「]");
    assert_eq!(stressed("\\*「a」\\*で"), "*「a」*で");
}

#[test]
fn what_is_read_is_found_where_it_was_written() {
    let source = "これは**「重要」**です\n\n次";
    let blocks = parse(source);
    assert_eq!(&source[blocks[1].source.clone()], "次");
}
