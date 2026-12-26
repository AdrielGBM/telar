//! What holds for a text however it came to be what it is.

use std::collections::{HashMap, HashSet};

use test_generated::{Strategy, any, collection, law};

use super::super::model_tests::texts;
use super::super::{BlockId, Row};
use super::*;

/// `blocks` with no id, and none settled: what they say and where.
fn said(blocks: &[Rc<Block>]) -> Blocks {
    let nobody = BlockId(0);
    let kind = |kind: &BlockKind| match kind {
        BlockKind::Quote { alert, blocks } => BlockKind::Quote {
            alert: *alert,
            blocks: said(blocks),
        },
        BlockKind::Footnote { label, blocks } => BlockKind::Footnote {
            label: label.clone(),
            blocks: said(blocks),
        },
        BlockKind::List {
            first,
            loose,
            items,
        } => BlockKind::List {
            first: *first,
            loose: *loose,
            items: items
                .iter()
                .map(|item| Item {
                    id: nobody,
                    blocks: said(&item.blocks),
                    ..item.clone()
                })
                .collect(),
        },
        BlockKind::Table {
            columns,
            head,
            rows,
        } => BlockKind::Table {
            columns: columns.clone(),
            head: head.clone(),
            rows: rows
                .iter()
                .map(|row| Row {
                    id: nobody,
                    ..row.clone()
                })
                .collect(),
        },
        kind => kind.clone(),
    };
    let blocks = blocks.iter().map(|block| {
        Rc::new(Block {
            id: nobody,
            settled: false,
            source: block.source.clone(),
            kind: kind(&block.kind),
        })
    });
    blocks.collect()
}

fn every_id(blocks: &[Rc<Block>], out: &mut Vec<BlockId>) {
    for block in blocks {
        out.push(block.id);
        match &block.kind {
            BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => {
                every_id(blocks, out);
            }
            BlockKind::List { items, .. } => {
                for item in items.iter() {
                    out.push(item.id);
                    every_id(&item.blocks, out);
                }
            }
            BlockKind::Table { rows, .. } => out.extend(rows.iter().map(|row| row.id)),
            _ => {}
        }
    }
}

fn check_ids(blocks: &[Rc<Block>], source: &str) {
    let mut ids = Vec::new();
    every_id(blocks, &mut ids);
    let once: HashSet<BlockId> = ids.iter().copied().collect();
    assert_eq!(once.len(), ids.len(), "an id twice in {source:?}");
}

/// The blocks of `source` as the parser reads it in one go.
fn read_at_once(source: &str) -> Blocks {
    let reading = read(source, 0..source.len(), Known(&[]), &mut 0);
    said(&reading.blocks)
}

/// `source` cut before each of the letters `cuts` counts.
fn cut<'a>(source: &'a str, cuts: &[usize]) -> Vec<&'a str> {
    let letters: Vec<usize> = source.char_indices().map(|(at, _)| at).collect();
    let mut ends: Vec<usize> = match letters.is_empty() {
        true => Vec::new(),
        false => cuts.iter().map(|at| letters[at % letters.len()]).collect(),
    };
    ends.push(source.len());
    ends.sort_unstable();
    ends.into_iter().map(|end| &source[..end]).collect()
}

fn cuts() -> impl Strategy<Value = Vec<usize>> {
    collection::vec(any::<usize>(), 0..12)
}

#[test]
fn a_text_grown_by_any_pieces_reads_as_it_does_at_once() {
    law(6_000, (texts(), cuts()), |(source, cuts)| {
        let mut growth = Growth::default();
        for text in cut(&source, &cuts) {
            growth.follow(text);
            assert_eq!(
                said(growth.blocks()),
                read_at_once(text),
                "{text:?} of {cuts:?}"
            );
            check_ids(growth.blocks(), text);
        }
    });
}

#[test]
fn a_text_changed_to_any_other_reads_as_it_does_at_once() {
    let pieces = (texts(), texts(), texts(), texts());
    law(6_000, pieces, |(before, was, now, after)| {
        let mut growth = Growth::default();
        for middle in [&was, &now, &was] {
            let text = format!("{before}{middle}{after}");
            growth.follow(&text);
            assert_eq!(said(growth.blocks()), read_at_once(&text), "{text:?}");
            check_ids(growth.blocks(), &text);
        }
    });
}

#[test]
fn a_settled_block_stays_where_it_is_and_changes_only_by_what_it_names() {
    law(3_000, (texts(), cuts()), |(source, cuts)| {
        let mut growth = Growth::default();
        let mut settled: HashMap<BlockId, Rc<Block>> = HashMap::new();
        for text in cut(&source, &cuts) {
            growth.follow(text);
            let blocks = growth.blocks();
            for (id, was) in &settled {
                let Some(now) = blocks.iter().find(|block| block.id == *id) else {
                    let written = &text[was.source.clone()];
                    assert!(written.contains(']'), "{was:?} went from {text:?}");
                    continue;
                };
                assert!(now.settled);
                assert_eq!(now.source, was.source);
                let written = &text[was.source.clone()];
                assert!(Rc::ptr_eq(now, was) || written.contains(']'), "{written:?}");
            }
            let now = blocks.iter().filter(|block| block.settled);
            settled = now.map(|block| (block.id, Rc::clone(block))).collect();
        }
    });
}
