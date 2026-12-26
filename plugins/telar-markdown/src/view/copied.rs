//! What a block that is not built is copied as: the words one that is built is.

use crate::document::{Block, BlockKind, Blocks, Held, Words};
use crate::view::outline::Outline;

/// The words of `block`, a line for each it is drawn on, the cells of a table's row with a tab between them; `None` for one that says none.
pub(crate) fn copied(block: &Block, outline: &Outline) -> Option<String> {
    let mut lines = Vec::new();
    add(&mut lines, block, outline);
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn add_all(lines: &mut Vec<String>, blocks: &Blocks, outline: &Outline) {
    for block in blocks.iter() {
        add(lines, block, outline);
    }
}

fn add(lines: &mut Vec<String>, block: &Block, outline: &Outline) {
    match &block.kind {
        BlockKind::Words(words) | BlockKind::Heading { words, .. } => {
            lines.push(said(words, outline));
        }
        BlockKind::Code { code, .. } => lines.push(code.to_string()),
        BlockKind::Quote { blocks, .. } => add_all(lines, blocks, outline),
        BlockKind::List { items, .. } => {
            for item in items.iter() {
                add_all(lines, &item.blocks, outline);
            }
        }
        BlockKind::Table { head, rows, .. } => {
            let rows = rows.iter().map(|row| &row.cells);
            for cells in std::iter::once(head).chain(rows) {
                let cells = cells.iter().map(|cell| said(cell, outline));
                lines.push(cells.collect::<Vec<_>>().join("\t"));
            }
        }
        BlockKind::Picture(picture) => {
            lines.push(match picture.description.is_empty() {
                true => picture.address.to_string(),
                false => picture.description.to_string(),
            });
        }
        BlockKind::Footnote { .. } | BlockKind::Rule => {}
    }
}

/// `words` as they are copied, without the number of a footnote they refer to.
fn said(words: &Words, outline: &Outline) -> String {
    let runs = words.runs.iter();
    runs.map(|run| match &run.held {
        Some(Held::Footnote(label)) if outline.number(label).is_some() => "",
        Some(Held::Picture(picture)) if run.range.is_empty() => &picture.address,
        _ => &words.text[run.range.clone()],
    })
    .collect()
}
