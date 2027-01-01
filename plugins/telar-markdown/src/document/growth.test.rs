use super::super::tests::{outline_of, parse};
use super::super::{BlockId, Words};
use super::*;
use crate::MarkdownDocument;

fn following(texts: &[&str]) -> MarkdownDocument {
    let mut document = MarkdownDocument::default();
    texts.iter().for_each(|text| document.follow(text));
    document
}

fn ids(document: &MarkdownDocument) -> Vec<BlockId> {
    document.blocks().iter().map(|block| block.id).collect()
}

fn words(block: &Block) -> &Words {
    match &block.kind {
        BlockKind::Words(words) | BlockKind::Heading { words, .. } => words,
        kind => panic!("no words in {kind:?}"),
    }
}

fn has_link(block: &Block) -> bool {
    words(block).runs.iter().any(|run| run.held.is_some())
}

fn items(block: &Block) -> &[Item] {
    match &block.kind {
        BlockKind::List { items, .. } => items,
        kind => panic!("no items in {kind:?}"),
    }
}

/// Follows `text` with `more` after it, answering its blocks before and after.
fn grown(text: &str, more: &str) -> (Blocks, Blocks) {
    let mut document = following(&[text]);
    let before = Rc::clone(document.blocks());
    document.follow(&format!("{text}{more}"));
    (before, Rc::clone(document.blocks()))
}

#[test]
fn a_block_the_next_one_closed_is_the_same_as_the_text_grows() {
    let (before, after) = grown("# Title\n\nOne\n\nTwo\n", "goes on\n\nThree");

    assert!(before[0].settled && before[1].settled && !before[2].settled);
    assert!(Rc::ptr_eq(&before[0], &after[0]));
    assert!(Rc::ptr_eq(&before[1], &after[1]));
    assert_eq!(
        before[2].id, after[2].id,
        "the one being written keeps its id"
    );
    assert_eq!(&*words(&after[2]).text, "Two goes on");
}

#[test]
fn a_line_not_ended_settles_nothing() {
    let (before, after) = grown("One\n=", " two\n\nText");
    assert!(!before[0].settled);
    assert!(matches!(before[0].kind, BlockKind::Heading { .. }));
    assert!(matches!(after[0].kind, BlockKind::Words(_)));
    assert_ne!(
        before[0].id, after[0].id,
        "a title is another block than words"
    );
}

#[test]
fn a_definition_that_comes_late_changes_only_the_blocks_that_name_it() {
    let text = "See [the guide] here.\n\nNothing here.\n\nLast\n\n";
    let (before, after) = grown(text, "[The  Guide]: /guide 'Guide'\n");

    assert!(!has_link(&before[0]) && has_link(&after[0]));
    assert_eq!(before[0].id, after[0].id);
    assert!(Rc::ptr_eq(&before[1], &after[1]));
}

#[test]
fn a_definition_still_being_written_is_followed_as_it_grows() {
    let document = following(&["[a]\n\nb\n\nc\n\n[a]: /x", "[a]\n\nb\n\nc\n\n[a]: /xy\n"]);
    let Some(super::super::Held::Link(link)) = &words(&document.blocks()[0]).runs[0].held else {
        panic!("a link");
    };
    assert_eq!(&*link.address, "/xy");
}

#[test]
fn the_first_definition_of_a_name_is_the_one_that_counts_however_late_the_second_comes() {
    let whole = "[a]: /one\n\nb\n\nc\n\n[a]: /two\n\n[a]";
    let document = following(&["[a]: /one\n\nb\n\nc\n\n", whole]);
    assert_eq!(outline_of(document.blocks()), outline_of(&parse(whole)));
    let Some(super::super::Held::Link(link)) = &words(&document.blocks()[2]).runs[0].held else {
        panic!("a link");
    };
    assert_eq!(&*link.address, "/one");
}

#[test]
fn a_footnote_is_referred_to_once_it_is_defined_and_from_blocks_after_it_too() {
    let (before, after) = grown("Said[^1].\n\nMore.\n\n", "[^1]: Who.\n\nAlso[^1].\n\nEnd");
    assert!(!has_link(&before[0]) && has_link(&after[0]));
    assert!(Rc::ptr_eq(&before[1], &after[1]) || before[1].id == after[1].id);
    assert!(has_link(&after[3]), "{after:?}");
}

#[test]
fn a_definition_taken_out_takes_its_links_with_it() {
    let document = following(&["[a]\n\nb\n\nc\n\n[a]: /x\n", "[a]\n\nb\n\nc\n\nd\n"]);
    assert!(!has_link(&document.blocks()[0]));
}

#[test]
fn the_items_of_a_list_being_written_stay_and_turning_loose_changes_no_item() {
    let (before, after) = grown("- one\n- two\n", "\n- thr");

    let (were, are) = (items(&before[0]), items(&after[0]));
    assert_eq!(before[0].id, after[0].id);
    assert!(Rc::ptr_eq(&were[0].blocks, &are[0].blocks));
    assert_eq!(were[1].id, are[1].id);
    assert!(matches!(
        before[0].kind,
        BlockKind::List { loose: false, .. }
    ));
    assert!(matches!(after[0].kind, BlockKind::List { loose: true, .. }));
}

#[test]
fn an_edit_leaves_the_blocks_around_it_their_ids() {
    let was = "First\n\nSecond\n\nThird\n\nFourth\n\nFifth";
    let mut document = following(&[was]);
    let before = ids(&document);

    document.follow("First\n\nSecond\n\nNew\n\nChanged third\n\nFourth\n\nFifth");
    let after = ids(&document);

    assert_eq!(after[..2], before[..2]);
    assert_eq!(after[4..], before[3..]);
    assert!(!before.contains(&after[3]) || after[2] != after[3]);
}

#[test]
fn a_text_put_in_place_of_another_reads_as_it_does_alone() {
    let document = following(&["- a\n\nfoo\n\nbar", "- a\n\n  foo\n\nbar"]);
    assert_eq!(document.blocks().len(), 2);
    assert_eq!(items(&document.blocks()[0])[0].blocks.len(), 2);
}

#[test]
fn a_table_settles_the_words_above_it_only_once_the_line_under_its_header_is_whole() {
    let (before, after) = grown("Words\n| a |\n|-|", "x\n");
    assert!(!before[0].settled);
    assert_eq!(
        outline_of(&after),
        outline_of(&parse("Words\n| a |\n|-|x\n"))
    );

    let (before, after) = grown("Words\n| a |\n|-|\n", "| b |\n");
    assert!(before[0].settled);
    assert!(Rc::ptr_eq(&before[0], &after[0]));
}

#[test]
fn words_that_may_be_a_table_settle_what_is_above_only_once_the_line_under_them_is_whole() {
    for text in ["* Item\n|---\n    | - |", "Words\n  | a \\\n|-"] {
        let (before, after) = grown(text, "x|\n");
        assert!(!before[0].settled, "{text:?}");
        assert_eq!(
            outline_of(&after),
            outline_of(&parse(&format!("{text}x|\n")))
        );
    }
}

#[test]
fn an_edit_of_the_line_that_closed_a_block_opens_it_again() {
    let after = "> Said\n|-|-|\n> ";
    let document = following(&["> Said\n|-|-|\n> |-|-|\n", after]);
    assert_eq!(outline_of(document.blocks()), outline_of(&parse(after)));
}

#[test]
fn code_left_open_in_an_item_keeps_its_last_line_as_a_name_in_it_comes_to_be_defined() {
    let text = "- ```\n  [^1]\n\nWords\n\n";
    let (_, after) = grown(text, "[^1]: Who.\n");
    assert_eq!(
        outline_of(&after),
        outline_of(&parse(&format!("{text}[^1]: Who.\n")))
    );
}

#[test]
fn a_footnote_set_in_under_another_is_still_one_as_the_text_grows() {
    let (_, after) = grown("Words\n[^1]: \n    [^2]: ", "\nMore\n\nLast");
    assert_eq!(
        outline_of(&after),
        outline_of(&parse("Words\n[^1]: \n    [^2]: \nMore\n\nLast"))
    );
}
