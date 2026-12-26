//! Texts written to be slow or deep to read. A reading that grew with the square of their length would not end here.

use super::tests::parse;
use super::*;

const LENGTH: usize = 200_000;

#[test]
fn a_text_of_one_mark_over_and_over_is_read() {
    for mark in [
        "[", "]", "*", "_", "~", "`", ">", "|", "!", "<", "&", "\\", "- ", "1. ", "* ", "> ",
        "[](", "![", "[^", "<!--", "<br", "**a ", "*a **a ", "a@", "www.", "://", "http://a",
        "`a``", "|a", "[a][", "[a]: b\n", "> - ", "~~~\n", "# ", "\n", "が**「", "」**が",
    ] {
        let source = mark.repeat(LENGTH / mark.len());
        let blocks = parse(&source);
        assert!(blocks.iter().all(|block| block.source.end <= source.len()));
    }
}

#[test]
fn a_text_of_marks_that_open_and_never_close_is_read() {
    for (open, close) in [
        ("[", "](a)"),
        ("*a ", "*"),
        ("<b>", "</b>"),
        ("`", "``"),
        ("- a\n  ", ""),
    ] {
        let half = LENGTH / 2;
        let source = open.repeat(half / open.len()) + &close.repeat(half / close.len().max(1));
        parse(&source);
    }
}

#[test]
fn a_table_of_short_rows_under_a_wide_head_is_read() {
    let columns = 2_000;
    let source = format!(
        "{}\n{}\n{}\nlast",
        "|a".repeat(columns),
        "|-".repeat(columns),
        "|b\n".repeat(columns)
    );
    let blocks = parse(&source);
    let [table, left_over, last] = &blocks[..] else {
        panic!("a table, its last rows as words, and what follows it");
    };
    let BlockKind::Table { rows, .. } = &table.kind else {
        panic!("a table");
    };
    assert!(rows.iter().all(|row| row.cells.len() == columns));
    assert!(table.source.end < left_over.source.start);
    assert_eq!(&source[last.source.clone()], "last");
}
