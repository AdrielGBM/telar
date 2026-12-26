//! What is drawn of a text that has not all arrived.

use test_generated::{any, collection, law};

use super::super::model_tests::texts;
use super::super::tests::outline_of;
use super::*;
use crate::MarkdownDocument;

fn streamed(source: &str) -> MarkdownDocument {
    let mut document = MarkdownDocument::default();
    document.stream(source);
    document
}

fn shows(source: &str, expected: &str) {
    let shown = outline_of(streamed(source).blocks());
    let expected = outline_of(MarkdownDocument::parse(expected).blocks());
    assert_eq!(shown, expected, "{source:?}");
}

/// Every stretch of words and code `blocks` draw, in order.
fn drawn(blocks: &Blocks) -> Vec<String> {
    let mut said = Vec::new();
    for block in blocks.iter() {
        match &block.kind {
            BlockKind::Words(words) | BlockKind::Heading { words, .. } => {
                said.push(words.text.to_string());
            }
            BlockKind::Code { info, code, .. } => said.extend([info, code].map(|s| s.to_string())),
            BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => {
                said.extend(drawn(blocks));
            }
            BlockKind::List { items, .. } => {
                said.extend(items.iter().flat_map(|item| drawn(&item.blocks)));
            }
            BlockKind::Table { head, rows, .. } => {
                let cells = rows.iter().flat_map(|row| row.cells.iter());
                said.extend(head.iter().chain(cells).map(|cell| cell.text.to_string()));
            }
            BlockKind::Picture(picture) => said.push(picture.description.to_string()),
            BlockKind::Rule => {}
        }
    }
    said
}

const REPLY: &str = "# How to **ship** it

Here is the *short* version, with `code` in it and ~~nothing~~ **struck, *all* of it**. See [the
guide](https://example.com/guide \"The guide\") or https://example.com/a?b=1 for more; AT&amp;T
agrees!

Setext
======

1. First, run `cargo test`:

   ```sh
   cargo test | grep ok # and wait
   echo \"a [b] *c*\"
   ```

2. Then __merge__
   - nested with snake_case_words
   - [ ] not done
   - [x] done

> [!NOTE]
> A quote of *two
> lines*, one <br> broken.

| Name | Value |
|:-----|------:|
| `a\\|b` | **1** |
| b[0] | [2](/x) |

![A chart](chart.png \"Sales\")

Words ![inline](x.png) and <https://example.com/auto> then 2 * 3 < 7 [1].

***

- one

- two\\* escaped

The end.
";

#[test]
fn every_part_of_a_reply_draws_only_words_the_whole_of_it_draws() {
    let whole = drawn(MarkdownDocument::parse(REPLY).blocks());
    let mut document = MarkdownDocument::default();
    for (cut, _) in REPLY.char_indices() {
        document.stream(&REPLY[..cut]);
        for words in drawn(document.blocks()) {
            assert!(
                whole.iter().any(|whole| whole.starts_with(&words)),
                "{words:?} drawn of the text up to {:?}",
                &REPLY[cut.saturating_sub(40)..cut]
            );
        }
    }
}

#[test]
fn a_reply_read_whole_after_it_arrived_is_the_one_read_at_once() {
    let mut document = MarkdownDocument::default();
    for (cut, _) in REPLY.char_indices() {
        document.stream(&REPLY[..cut]);
    }
    let arrived: Vec<_> = document.blocks().iter().map(|block| block.id).collect();
    document.follow(REPLY);
    let whole = document.blocks();
    assert!(whole.iter().map(|block| block.id).eq(arrived));
    assert_eq!(
        outline_of(whole),
        outline_of(MarkdownDocument::parse(REPLY).blocks())
    );
}

#[test]
fn what_is_open_in_the_last_words_reads_as_if_it_ended_there() {
    shows("a **bold", "a **bold**");
    shows("a **bold ", "a **bold**");
    shows("a **bold and *both", "a **bold and *both***");
    shows("a ~~struck", "a ~~struck~~");
    shows("a `code of", "a `code of`");
    shows("a ``code ` of", "a ``code ` of``");
    shows("- an *item", "- an *item*");
    shows("> a *quote\n> goes", "> a *quote\n> goes*");
    shows("# a **title", "# a **title**");
    shows("|a|b|\n|-|-|\n|**x", "|a|b|\n|-|-|\n|**x**");
    shows(
        "done *here* and `there` and snake_case",
        "done *here* and `there` and snake_case",
    );
}

#[test]
fn a_link_still_arriving_is_its_words_and_goes_nowhere() {
    for open in [
        "see [the *guide",
        "see [the *guide*",
        "see [the *guide*]",
        "see [the *guide*](/x",
    ] {
        shows(open, "see the *guide*");
    }
    shows("see **[the guide](/x \"a", "see **the guide**");
    shows("see [the guide](/x) now", "see [the guide](/x) now");
    for whole in [
        "see [the guide](https://example.com/a)",
        "see [the guide](https://example.com/a).",
    ] {
        shows(whole, whole);
    }
    let mail = outline_of(streamed("write to me@example.co").blocks());
    assert!(
        mail.contains("me@example.co") && !mail.contains("link="),
        "{mail}"
    );
}

#[test]
fn what_may_still_be_anything_is_held_back() {
    for held in [
        "-",
        "- ",
        "#",
        "## ",
        ">",
        "> ",
        "1",
        "1.",
        "1. ",
        "*",
        "**",
        "_",
        "`",
        "``",
        "```",
        "```ru",
        "~~~",
        "|",
        "| a | b |",
        "| a | b |\n",
        "| a | b |\n|--",
        "- [",
        "- [ ",
        "- [x]",
        "[a]: /x",
        "![",
        "![a chart",
        "![a chart](x.p",
        "https://exam",
        "http",
        "www.exa",
        "<br",
        "<https://a",
        "&am",
        "[^1",
        "[1]",
        "\\",
        "> [!NO",
    ] {
        assert_eq!(drawn(streamed(held).blocks()).concat(), "", "{held:?}");
        shows(&format!("words\n\n{held}"), "words\n\n");
    }
}

#[test]
fn what_was_held_back_is_drawn_as_soon_as_it_is_known() {
    shows("| a | b |\n|---|---|\n", "| a | b |\n|---|---|\n");
    shows("| a | b |\nwords", "| a | b |\nwords");
    shows("- a", "- a");
    shows("1984 was", "1984 was");
    shows("https://example.com/a now", "https://example.com/a now");
    shows("a & b", "a & b");
    shows("2 < 3", "2 < 3");
    shows("a[i", "a\\[i");
    shows("a[0] = 1", "a[0] = 1");
}

#[test]
fn a_block_of_code_is_drawn_as_it_arrives_but_for_its_closing_fence() {
    shows("```rs\nlet a = b[", "```rs\nlet a = b[");
    shows("```sh\n| grep **", "```sh\n| grep **");
    shows("```rs\nlet a;\n``", "```rs\nlet a;\n");
    shows("- ```rs\n  let a;\n  ``", "- ```rs\n  let a;\n");
}

#[test]
fn any_text_arriving_in_any_pieces_ends_as_the_one_read_at_once() {
    law(
        2_000,
        (texts(), collection::vec(any::<usize>(), 0..8)),
        |(text, cuts)| {
            let mut document = MarkdownDocument::default();
            for cut in cuts {
                let cut = text.floor_char_boundary(cut % (text.len() + 1));
                document.stream(&text[..cut]);
                assert!(
                    document
                        .blocks()
                        .iter()
                        .all(|block| block.source.end <= cut),
                    "{text:?}"
                );
            }
            document.follow(&text);
            let whole = MarkdownDocument::parse(&text);
            assert_eq!(
                outline_of(document.blocks()),
                outline_of(whole.blocks()),
                "{text:?}"
            );
        },
    );
}
