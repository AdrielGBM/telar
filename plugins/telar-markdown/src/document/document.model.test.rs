//! What holds for the document of any text.

use test_generated::{Strategy, any, collection, law};

use super::emphasis::DIVIDERS;
use super::tests::parse;
use super::*;

/// What Markdown gives a meaning to, so most texts made of it read as something.
const PIECES: [&str; 46] = [
    "a",
    "b c",
    " ",
    "  ",
    "\n",
    "\n\n",
    "    ",
    "# ",
    "- ",
    "1. ",
    "> ",
    "- [ ] ",
    "* ",
    "**",
    "_",
    "~~",
    "`",
    "```\n",
    "```rust\n",
    "[",
    "]",
    "](/x)",
    "![",
    "[^1]",
    "[^1]: ",
    "[a]: /y\n",
    "|",
    "| - |",
    "|-|-|\n",
    "---\n",
    "<b>",
    "<br>",
    "<!--",
    "-->",
    "https://a.com",
    "www.b.org",
    "c@d.com",
    "\\",
    "&amp;",
    "が",
    "「",
    "」",
    "。",
    "é",
    "\r\n",
    "[!NOTE]",
];

pub(super) fn texts() -> impl Strategy<Value = String> {
    let piece = any::<usize>().prop_map(|pick| PIECES[pick % PIECES.len()]);
    collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
}

fn check_words(words: &Words, source: &str) {
    let mut at = 0;
    for run in words.runs.iter() {
        assert_eq!(run.range.start, at, "{words:?}");
        assert!(words.text.get(run.range.clone()).is_some(), "{words:?}");
        let is_picture = matches!(run.held, Some(Held::Picture(_)));
        assert!(is_picture || !run.range.is_empty(), "{words:?}");
        at = run.range.end;
    }
    assert_eq!(at, words.text.len(), "{words:?}");
    assert!(!words.text.contains(DIVIDERS), "{source:?}");
}

fn check(blocks: &Blocks, within: Range<usize>, source: &str) {
    let mut at = within.start;
    for block in blocks.iter() {
        assert!(at <= block.source.start, "{block:?} in {within:?}");
        assert!(block.source.start <= block.source.end, "{block:?}");
        assert!(block.source.end <= within.end, "{block:?} in {within:?}");
        assert!(source.get(block.source.clone()).is_some(), "{block:?}");
        at = block.source.end;
        match &block.kind {
            BlockKind::Words(words) | BlockKind::Heading { words, .. } => {
                check_words(words, source)
            }
            BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => {
                check(blocks, block.source.clone(), source);
            }
            BlockKind::List { items, .. } => {
                for item in items.iter() {
                    assert!(item.source.end <= block.source.end, "{block:?}");
                    check(&item.blocks, item.source.clone(), source);
                }
            }
            BlockKind::Table {
                columns,
                head,
                rows,
            } => {
                for cells in std::iter::once(head).chain(rows.iter().map(|row| &row.cells)) {
                    assert_eq!(cells.len(), columns.len(), "{block:?}");
                    cells.iter().for_each(|words| check_words(words, source));
                }
            }
            BlockKind::Code { .. } | BlockKind::Picture(_) | BlockKind::Rule => {}
        }
    }
}

#[test]
fn every_block_stands_inside_what_holds_it_and_its_runs_cover_its_words() {
    law(2_000, texts(), |source| {
        check(&parse(&source), 0..source.len(), &source);
    });
}

#[test]
fn a_text_reads_the_same_each_time() {
    law(200, texts(), |source| {
        assert_eq!(parse(&source), parse(&source))
    });
}
