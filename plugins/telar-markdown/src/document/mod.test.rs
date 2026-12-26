use std::fmt::Write as _;

use super::*;
use crate::MarkdownDocument;

pub(super) fn parse(source: &str) -> Blocks {
    MarkdownDocument::parse(source).blocks().clone()
}

/// The document of `source`, a block a line, what is inside one set in under it.
fn outline(source: &str) -> String {
    outline_of(&parse(source))
}

pub(super) fn outline_of(blocks: &Blocks) -> String {
    let mut out = String::new();
    outline_blocks(blocks, 0, &mut out);
    out.truncate(out.trim_end().len());
    out
}

fn outline_blocks(blocks: &Blocks, depth: usize, out: &mut String) {
    for block in blocks.iter() {
        outline_block(&block.kind, depth, out);
    }
}

fn outline_block(kind: &BlockKind, depth: usize, out: &mut String) {
    let mut line = |says: String| writeln!(out, "{}{says}", "  ".repeat(depth)).unwrap();
    match kind {
        BlockKind::Words(words) => line(format!("words {}", marked(words))),
        BlockKind::Heading { level, words } => line(format!("h{} {}", level.get(), marked(words))),
        BlockKind::Code { info, code, closed } => {
            let open = if *closed { "" } else { " open" };
            line(format!("code[{info}]{open} {code:?}"));
        }
        BlockKind::Quote { alert, blocks } => {
            line(format!("quote {alert:?}"));
            outline_blocks(blocks, depth + 1, out);
        }
        BlockKind::List {
            first,
            loose,
            items,
        } => {
            line(format!("list {first:?} loose:{loose}"));
            for item in items.iter() {
                let task = item.task.as_ref().map(|task| task.checked);
                writeln!(out, "{}item {task:?}", "  ".repeat(depth + 1)).unwrap();
                outline_blocks(&item.blocks, depth + 2, out);
            }
        }
        BlockKind::Table {
            columns,
            head,
            rows,
        } => {
            line(format!("table {columns:?}"));
            for cells in std::iter::once(head).chain(rows.iter().map(|row| &row.cells)) {
                let cells: Vec<String> = cells.iter().map(marked).collect();
                writeln!(out, "{}{}", "  ".repeat(depth + 1), cells.join(" | ")).unwrap();
            }
        }
        BlockKind::Picture(picture) => line(format!("picture {}", pictured(picture))),
        BlockKind::Footnote { label, blocks } => {
            line(format!("footnote {label}"));
            outline_blocks(blocks, depth + 1, out);
        }
        BlockKind::Rule => line("rule".to_string()),
    }
}

/// `words` with what sets each run apart written around it: `{strong link=… :its text}`.
fn marked(words: &Words) -> String {
    let runs = words.runs.iter().map(|run| {
        let text = &words.text[run.range.clone()];
        let Marks {
            emphasis,
            strong,
            strikethrough,
            code,
        } = run.marks;
        let mut says: Vec<String> = [
            (emphasis, "em"),
            (strong, "strong"),
            (strikethrough, "strike"),
            (code, "code"),
        ]
        .into_iter()
        .filter(|(is_so, _)| *is_so)
        .map(|(_, name)| name.to_string())
        .collect();
        match &run.held {
            Some(Held::Link(link)) => says.push(format!("link={}", link.address)),
            Some(Held::Picture(picture)) => says.push(format!("picture={}", pictured(picture))),
            Some(Held::Footnote(label)) => says.push(format!("note={label}")),
            None => {}
        }
        match says.is_empty() {
            true => text.to_string(),
            false => format!("{{{}:{text}}}", says.join(" ")),
        }
    });
    runs.collect::<String>().replace('\n', "⏎")
}

fn pictured(picture: &Picture) -> String {
    let link = picture
        .link
        .as_ref()
        .map(|link| format!(" to {}", link.address));
    format!(
        "{:?}@{}{}",
        picture.description,
        picture.address,
        link.unwrap_or_default()
    )
}

#[track_caller]
fn reads(source: &str, expected: &[&str]) {
    assert_eq!(outline(source), expected.join("\n"), "{source:?}");
}

#[test]
fn paragraphs_and_titles_are_told_apart_by_level() {
    reads(
        "# One\n\nSome words\nover two lines.\n\nTwo\n---\n\n###### Six ######",
        &[
            "h1 One",
            "words Some words over two lines.",
            "h2 Two",
            "h6 Six",
        ],
    );
}

#[test]
fn marks_nest_and_cut_the_words_into_runs() {
    reads(
        "a *b **c** d* ~~e~~ `f *g*`",
        &["words a {em:b }{em strong:c}{em: d} {strike:e} {code:f *g*}"],
    );
}

#[test]
fn a_line_is_broken_where_it_says_so() {
    reads(
        "one  \ntwo\\\nthree<br>four<BR />\nfive\nsix",
        &["words one⏎two⏎three⏎four⏎five six"],
    );
}

#[test]
fn a_link_keeps_the_marks_of_its_words_and_its_title() {
    reads(
        "[a **b** `c`](/guide \"Read it\") and [later][x]\n\n[x]: https://example.com",
        &[
            "words {link=/guide:a }{strong link=/guide:b}{link=/guide: }{code link=/guide:c} and {link=https://example.com:later}",
        ],
    );
    let blocks = parse("[a](/guide \"Read it\")");
    let BlockKind::Words(words) = &blocks[0].kind else {
        panic!("a paragraph");
    };
    let Some(Held::Link(link)) = &words.runs[0].held else {
        panic!("a link");
    };
    assert_eq!(link.title.as_deref(), Some("Read it"));
}

#[test]
fn a_reference_nothing_defines_is_its_own_words() {
    reads("[a][b] and [^1]", &["words [a][b] and [^1]"]);
}

#[test]
fn a_link_gives_the_address_it_is_and_none_for_what_no_application_may_open() {
    let uri = |address: &str| {
        let link = Link {
            address: address.into(),
            title: None,
        };
        link.uri().map(|uri| uri.as_str().to_string())
    };
    assert_eq!(
        uri("https://example.com/canción y más").as_deref(),
        Some("https://example.com/canci%C3%B3n%20y%20m%C3%A1s")
    );
    assert_eq!(uri("docs/guide.md"), None);
    assert_eq!(uri("javascript:alert(1)"), None);
}

#[test]
fn a_bare_address_is_a_link_up_to_the_punctuation_after_it() {
    reads(
        "See https://example.com/a_b_c, (https://example.com/x_(y)) or www.example.com. Ask me@example.com!",
        &[
            "words See {link=https://example.com/a_b_c:https://example.com/a_b_c}, \
             ({link=https://example.com/x_(y):https://example.com/x_(y)}) or \
             {link=http://www.example.com:www.example.com}. Ask {link=mailto:me@example.com:me@example.com}!",
        ],
    );
    reads(
        "<https://example.com/a?b=1&c=2> and <me@example.com>",
        &[
            "words {link=https://example.com/a?b=1&c=2:https://example.com/a?b=1&c=2} and {link=mailto:me@example.com:me@example.com}",
        ],
    );
    reads(
        "**https://example.com** in bold",
        &["words {strong link=https://example.com:https://example.com} in bold"],
    );
}

#[test]
fn a_bare_address_in_code_in_a_link_or_that_may_be_a_file_is_left_as_it_is() {
    reads(
        "`https://example.com` [https://a.com and more](/b) main.rs, ssh://host and file:///etc",
        &[
            "words {code:https://example.com} {link=/b:https://a.com and more} main.rs, ssh://host and file:///etc",
        ],
    );
}

#[test]
fn a_bare_address_is_told_from_words_written_beside_it_with_no_space() {
    reads(
        "連絡先はme@example.com、また次も",
        &["words 連絡先は{link=mailto:me@example.com:me@example.com}、また次も"],
    );
    reads(
        "次はwww.example.comへ",
        &["words 次は{link=http://www.example.com:www.example.com}へ"],
    );
    reads(
        "https://example.com/a。次 https://example.comを見て https://es.wikipedia.org/wiki/Canción",
        &[
            "words {link=https://example.com/a:https://example.com/a}。次 \
             {link=https://example.com:https://example.com}を見て \
             {link=https://es.wikipedia.org/wiki/Canción:https://es.wikipedia.org/wiki/Canción}",
        ],
    );
}

#[test]
fn a_picture_alone_in_its_paragraph_is_a_block_and_one_among_words_a_run() {
    reads(
        "![A *red* cat](cat.png \"Cat\")\n\n[![](badge.svg)](/ci)\n\nSee ![it](a.png) here.",
        &[
            "picture \"A red cat\"@cat.png",
            "picture \"\"@badge.svg to /ci",
            "words See {picture=\"it\"@a.png:it} here.",
        ],
    );
}

#[test]
fn a_fence_says_its_language_and_whether_it_was_closed() {
    reads(
        "```rust,ignore\nfn a() {}\n\n```\n\n    set in\n      by four\n\n~~~\nopen\n",
        &[
            "code[rust,ignore] \"fn a() {}\\n\"",
            "code[] \"set in\\n  by four\"",
            "code[] open \"open\"",
        ],
    );
    reads("```\n```", &["code[] \"\""]);
    reads("```", &["code[] open \"\""]);
    reads(
        "> ```\n> a\n> ```\nafter",
        &["quote None", "  code[] \"a\"", "words after"],
    );
    reads(
        "> ```\n> a\nafter",
        &["quote None", "  code[] open \"a\"", "words after"],
    );
}

#[test]
fn a_quote_holds_blocks_and_an_alert_says_what_it_is() {
    reads(
        "> a\n>\n> > b\n\n> [!WARNING]\n> Hot *water*",
        &[
            "quote None",
            "  words a",
            "  quote None",
            "    words b",
            "quote Some(Warning)",
            "  words Hot {em:water}",
        ],
    );
}

#[test]
fn a_list_says_its_first_number_and_whether_its_items_stand_apart() {
    reads(
        "3. a\n4. b\n   - c\n   - d\n\n* e\n\n* f",
        &[
            "list Some(3) loose:false",
            "  item None",
            "    words a",
            "  item None",
            "    words b",
            "    list None loose:false",
            "      item None",
            "        words c",
            "      item None",
            "        words d",
            "list None loose:true",
            "  item None",
            "    words e",
            "  item None",
            "    words f",
        ],
    );
}

#[test]
fn a_task_says_whether_it_is_done_and_where_its_box_is_written() {
    let source = "- [ ] buy\n- [x] sell\n- wait";
    reads(
        source,
        &[
            "list None loose:false",
            "  item Some(false)",
            "    words buy",
            "  item Some(true)",
            "    words sell",
            "  item None",
            "    words wait",
        ],
    );
    let blocks = parse(source);
    let BlockKind::List { items, .. } = &blocks[0].kind else {
        panic!("a list");
    };
    let boxes: Vec<&str> = items
        .iter()
        .filter_map(|item| Some(&source[item.task.as_ref()?.source.clone()]))
        .collect();
    assert_eq!(boxes, ["[ ]", "[x]"]);
}

#[test]
fn a_table_has_a_cell_for_every_column() {
    reads(
        "| a | b | c | d |\n| :- | :-: | -: | - |\n| **1** | `x\\|y` |\n| 1<br>2 | 2 | 3 | 4 | 5 |",
        &[
            "table [Some(Left), Some(Center), Some(Right), None]",
            "  a | b | c | d",
            "  {strong:1} | {code:x|y} |  | ",
            "  1⏎2 | 2 | 3 | 4",
        ],
    );
}

#[test]
fn a_footnote_is_referred_to_by_its_label() {
    reads(
        "So it is[^why].\n\n[^why]: Because.\n\n    And more.",
        &[
            "words So it is{note=why:why}.",
            "footnote why",
            "  words Because.",
            "  words And more.",
        ],
    );
}

#[test]
fn html_is_shown_as_it_is_written_but_for_breaks_and_comments() {
    reads(
        "a <b onclick=\"x()\">c</b> <!-- hidden -->d",
        &["words a <b onclick=\"x()\">c</b> d"],
    );
    reads(
        "<script>\nalert(1)\n</script>\n\n<!-- all of it -->\n\n<div><!-- a --><br>b</div>",
        &["words <script>⏎alert(1)⏎</script>", "words <div>⏎b</div>"],
    );
    reads(
        "<!-- never closed\n\n# Read me",
        &["words <!-- never closed⏎⏎# Read me"],
    );
}

#[test]
fn a_line_across_is_a_rule_and_front_matter_is_not_taken_apart() {
    reads("a\n\n***\n\nb", &["words a", "rule", "words b"]);
    reads("---\ntitle: A\n---", &["rule", "h2 title: A"]);
}

#[test]
fn what_each_block_was_read_from_is_known() {
    let source = "# One\n\n- a\n- b\n\n> c\n";
    let read: Vec<&str> = parse(source)
        .iter()
        .map(|block| &source[block.source.clone()])
        .collect();
    assert_eq!(read, ["# One", "- a\n- b", "> c"]);
}

#[test]
fn every_block_item_and_row_has_an_id_of_its_own() {
    let blocks = parse("- a\n  > b\n- c\n\n| d |\n| - |\n| e |\n| f |\n\ng");
    let mut ids = Vec::new();
    gather_ids(&blocks, &mut ids);
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!((ids.len(), count), (11, 11));
}

fn gather_ids(blocks: &Blocks, ids: &mut Vec<BlockId>) {
    for block in blocks.iter() {
        ids.push(block.id);
        match &block.kind {
            BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => {
                gather_ids(blocks, ids);
            }
            BlockKind::List { items, .. } => {
                for item in items.iter() {
                    ids.push(item.id);
                    gather_ids(&item.blocks, ids);
                }
            }
            BlockKind::Table { rows, .. } => ids.extend(rows.iter().map(|row| row.id)),
            _ => {}
        }
    }
}

fn depth_of(blocks: &Blocks) -> usize {
    let inside = blocks.iter().map(|block| match &block.kind {
        BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => {
            1 + depth_of(blocks)
        }
        BlockKind::List { items, .. } => {
            1 + items
                .iter()
                .map(|item| depth_of(&item.blocks))
                .max()
                .unwrap_or(0)
        }
        _ => 0,
    });
    inside.max().unwrap_or(0)
}

#[test]
fn what_is_nested_too_deep_is_read_as_plain_words() {
    let quotes = parse(&format!("{} a\n\nafter", ">".repeat(100)));
    assert_eq!(depth_of(&quotes), MAX_NESTING);
    assert!(
        outline(&format!("{} a", ">".repeat(100)))
            .ends_with(&format!("words {} a", ">".repeat(100 - MAX_NESTING)))
    );
    assert_eq!(quotes.len(), 2, "what comes after it is read as always");
    assert_eq!(
        depth_of(&parse(&format!("{}a", "- ".repeat(100)))),
        MAX_NESTING
    );
}

#[test]
fn a_picture_with_no_words_ends_a_paragraph_after_a_space() {
    let blocks = parse("See ![](/x)");
    let BlockKind::Words(words) = &blocks[0].kind else {
        panic!("{blocks:?}");
    };
    assert_eq!(&*words.text, "See");
    assert!(matches!(
        words.runs.last().unwrap().held,
        Some(Held::Picture(_))
    ));
}

#[test]
fn a_list_ends_with_its_last_item_and_not_with_a_definition_under_it() {
    let source = "- One\n- [Two]\n\n[Two]: /two\nMore";
    let blocks = parse(source);
    assert_eq!(&source[blocks[0].source.clone()], "- One\n- [Two]");
}
