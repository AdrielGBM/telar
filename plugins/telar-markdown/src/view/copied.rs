//! What a block that is not built is copied as: the words one that is built is, in plain text and as what they are.

use telar::{
    ClipboardContent, Destination, Direction, FormattedElement as Element, FormattedRun,
    FormattedText, FormattedWriter, absolute_address_of,
};

use crate::document::{Block, BlockKind, Blocks, Item, Row, Words};
use crate::view::blocks::shown;
use crate::view::drawing::{Drawing, direction};
use crate::view::words::{Piece, pieces, words_for};

/// `block` as a copy takes it from a page read in `around`; `None` for one that says nothing.
pub(crate) fn copied(
    block: &Block,
    drawing: &Drawing,
    around: Direction,
) -> Option<ClipboardContent> {
    let mut lines = Vec::new();
    add(&mut lines, block, drawing);
    let formatted = FormattedText::written(|out| write(out, block, drawing, around));
    (!lines.is_empty()).then(|| ClipboardContent::from(lines.join("\n")).with_formatted(formatted))
}

fn add_all(lines: &mut Vec<String>, blocks: &Blocks, drawing: &Drawing) {
    for block in blocks.iter() {
        add(lines, block, drawing);
    }
}

/// Adds the words of `block`, a line for each it is drawn on, the cells of a table's row with a tab between them.
fn add(lines: &mut Vec<String>, block: &Block, drawing: &Drawing) {
    match &block.kind {
        BlockKind::Words(words) | BlockKind::Heading { words, .. } => {
            lines.push(said(words, drawing));
        }
        BlockKind::Code { code, .. } => lines.push(code.to_string()),
        BlockKind::Quote { blocks, .. } => add_all(lines, blocks, drawing),
        BlockKind::List { items, .. } => {
            for item in items.iter() {
                add_all(lines, &item.blocks, drawing);
            }
        }
        BlockKind::Table { head, rows, .. } => {
            let rows = rows.iter().map(|row| &row.cells);
            for cells in std::iter::once(head).chain(rows) {
                let cells = cells.iter().map(|cell| said(cell, drawing));
                lines.push(cells.collect::<Vec<_>>().join("\t"));
            }
        }
        BlockKind::Picture(picture) => lines.push(said(&words_for(picture), drawing)),
        BlockKind::Footnote { .. } | BlockKind::Rule => {}
    }
}

fn said(words: &Words, drawing: &Drawing) -> String {
    let runs = runs(words, drawing).into_iter();
    runs.map(|run| run.words).collect()
}

/// `words` as they are copied, without the number of a footnote they refer to.
fn runs(words: &Words, drawing: &Drawing) -> Vec<FormattedRun> {
    let link = |to: &Destination| absolute_address_of(to).map(Element::Link);
    let run = |piece| match piece {
        Piece::Said { text, marks, to } => {
            let within = [
                to.as_ref().and_then(link),
                marks.emphasis.then_some(Element::Emphasis),
                marks.strikethrough.then_some(Element::Strikethrough),
                marks.code.then_some(Element::InlineCode),
                marks.strong.then_some(Element::Strong),
            ];
            FormattedRun {
                words: text,
                within: within.into_iter().flatten().collect(),
            }
        }
        Piece::Cites { cited, .. } => FormattedRun {
            words: cited.copied(),
            within: link(&cited.destination).into_iter().collect(),
        },
        Piece::Leaves { .. } | Piece::Reference { .. } | Piece::Pictured { .. } => {
            FormattedRun::default()
        }
    };
    let runs = pieces(words, drawing, |_| false).into_iter().map(run);
    runs.filter(|run| !run.words.is_empty()).collect()
}

fn write_all(out: &mut FormattedWriter, blocks: &Blocks, drawing: &Drawing, around: Direction) {
    for block in shown(blocks) {
        write(out, &block, drawing, around);
    }
}

fn write(out: &mut FormattedWriter, block: &Block, drawing: &Drawing, around: Direction) {
    let around = direction(&block.kind).unwrap_or(around);
    match &block.kind {
        BlockKind::Words(words) => write_words(out, words, drawing, around),
        BlockKind::Picture(picture) => write_words(out, &words_for(picture), drawing, around),
        BlockKind::Heading { level, words } => {
            let title = Element::Heading(drawing.level(*level));
            out.within_reading(around, title, |out| {
                let mut runs = runs(words, drawing);
                for run in &mut runs {
                    run.within.retain(|element| *element != Element::Strong);
                }
                out.say_runs(&runs);
            });
        }
        BlockKind::Code { code, .. } => {
            out.within_reading(Direction::Ltr, Element::Code, |out| out.say(code));
        }
        BlockKind::Quote { blocks, .. } => {
            out.within_reading(around, Element::Quote, |out| {
                write_all(out, blocks, drawing, around);
            });
        }
        BlockKind::List { first, items, .. } => {
            let list = match first {
                Some(first) => Element::NumberedList { first: *first },
                None => Element::List,
            };
            out.within_reading(around, list, |out| {
                for item in items.iter() {
                    write_item(out, item, drawing, around);
                }
            });
        }
        BlockKind::Table { head, rows, .. } => {
            out.within_reading(around, Element::Table, |out| {
                write_rows(out, head, rows, drawing);
            });
        }
        BlockKind::Footnote { .. } | BlockKind::Rule => {}
    }
}

fn write_words(out: &mut FormattedWriter, words: &Words, drawing: &Drawing, reading: Direction) {
    out.within_reading(reading, Element::Paragraph, |out| {
        out.say_runs(&runs(words, drawing));
    });
}

/// An item, whose words are its own where they are all it holds.
fn write_item(out: &mut FormattedWriter, item: &Item, drawing: &Drawing, around: Direction) {
    let blocks = shown(&item.blocks);
    let words = match blocks.as_slice() {
        [block] => match &block.kind {
            BlockKind::Words(words) => Some((words.clone(), direction(&block.kind))),
            BlockKind::Picture(picture) => Some((words_for(picture), direction(&block.kind))),
            _ => None,
        },
        _ => None,
    };
    match words {
        Some((words, reading)) => {
            out.within_reading(reading.unwrap_or(around), Element::ListItem, |out| {
                out.say_runs(&runs(&words, drawing));
            });
        }
        None => out.within_reading(around, Element::ListItem, |out| {
            write_all(out, &item.blocks, drawing, around);
        }),
    }
}

fn write_rows(out: &mut FormattedWriter, head: &[Words], rows: &[Row], drawing: &Drawing) {
    out.within(Element::Row, |out| {
        for name in head {
            out.within(Element::ColumnHeader, |out| out.say(&name.text));
        }
    });
    for row in rows {
        out.within(Element::Row, |out| {
            for cell in row.cells.iter() {
                out.within(Element::Cell, |out| out.say_runs(&runs(cell, drawing)));
            }
        });
    }
}
