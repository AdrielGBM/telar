//! A text that grows, read again only from the last of its blocks that more text may still change.
//!
//! CommonMark reads a text line by line, and a block of the outermost level that the next one closed is changed by nothing written later but a definition of a name it uses. So a block is [settled](Block::settled) once the next one starts on a line that is whole: kept as it is, and read again only when what it names comes to be defined, or defined as something else. A line not ended yet settles nothing, since `=` under a line underlines a title until a word follows it.

use std::ops::Range;
use std::rc::Rc;

use super::carry::{Change, carry};
use super::names::{Definitions, Known, Name, footnotes_named};
use super::reader::{Asked, Reading, read};
use super::{Block, BlockKind, Blocks, Item};

/// What was read of a text, to go on from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Growth {
    text: String,
    /// How many ids were given.
    given: u64,
    settled: Vec<Settled>,
    /// What the settled stretches define.
    defined: Definitions,
    blocks: Blocks,
}

/// A stretch of the text that is settled: a block, or some that only read as they do together, and what stands before them and leaves none.
#[derive(Clone, Debug)]
struct Settled {
    /// Where it ends, past the end of its last line.
    end: usize,
    /// Where the lines end that closed it.
    closed_by: usize,
    blocks: Vec<Rc<Block>>,
    links: Vec<Asked>,
    /// The footnotes it names, and whether each was defined when it was read.
    footnotes: Vec<(Name, bool)>,
}

impl Settled {
    fn of(
        source: &str,
        within: Range<usize>,
        closed_by: usize,
        reading: Reading,
        known: Known<'_>,
    ) -> Self {
        let end = within.end;
        let named = footnotes_named(&source[within]).into_iter();
        Self {
            end,
            closed_by,
            blocks: reading.blocks.iter().map(|block| settled(block)).collect(),
            links: reading.asked,
            footnotes: named
                .map(|name| {
                    let is_defined = known.has_footnote(&name);
                    (name, is_defined)
                })
                .collect(),
        }
    }

    /// Whether a name it uses means now what it meant when it was read.
    fn stands(&self, known: Known<'_>) -> bool {
        let mut links = self.links.iter();
        let mut footnotes = self.footnotes.iter();
        links.all(|asked| known.link(&asked.name) == asked.answer.as_ref())
            && footnotes.all(|(name, was_defined)| known.has_footnote(name) == *was_defined)
    }
}

impl Growth {
    pub(crate) fn blocks(&self) -> &Blocks {
        &self.blocks
    }

    /// Reads `source` in place of the text read before, from the last block that may have changed on.
    pub(crate) fn follow(&mut self, source: &str) {
        let change = Change::between(&self.text, source);
        if change.before == self.text.len() && change.before == source.len() {
            return;
        }
        if change.before < self.text.len() {
            self.unsettle_from(change.before);
        }
        let kept = self.settled.len();
        let standing: usize = self.settled.iter().map(|held| held.blocks.len()).sum();
        let rest = self.read_rest(source);
        let known = [&self.defined, &rest.defined];
        let known = Known(&known);
        for at in 0..self.settled.len() {
            if self.settled[at].stands(known) {
                continue;
            }
            let start = at.checked_sub(1).map_or(0, |above| self.settled[above].end);
            let within = start..self.settled[at].end;
            let reading = read(source, within.clone(), known, &mut self.given);
            let mut again = Settled::of(source, within, self.settled[at].closed_by, reading, known);
            let were = &self.settled[at].blocks;
            again.blocks = carry(&again.blocks, were, Change::none(source.len()));
            self.settled[at] = again;
        }
        let read_again = self.settled[kept..].iter().flat_map(|held| &held.blocks);
        let read_again: Vec<Rc<Block>> = read_again.chain(&rest.blocks).cloned().collect();
        let read_again = carry(&read_again, &self.blocks[standing..], change);
        let mut carried = read_again.iter().cloned();
        for held in &mut self.settled[kept..] {
            held.blocks = carried.by_ref().take(held.blocks.len()).collect();
        }
        let still = self.settled[..kept].iter().flat_map(|held| &held.blocks);
        self.blocks = still.chain(&read_again).cloned().collect();
        match source.strip_prefix(&*self.text) {
            Some(more) => self.text.push_str(more),
            None => self.text = source.to_owned(),
        }
    }

    /// Where the settled part of the text ends.
    fn settled_to(&self) -> usize {
        self.settled.last().map_or(0, |last| last.end)
    }

    /// Lets go of what a change from the byte `from` on may alter: a stretch stays where the lines that closed it are whole before the change.
    fn unsettle_from(&mut self, from: usize) {
        let closed = self.settled.partition_point(|held| held.closed_by <= from);
        self.settled.truncate(closed);
        let end = self.settled_to();
        self.defined = self.defined.split_before(end);
    }

    /// Reads the text from where the settled part ends, settling what is closed in it, and answers what is left past that.
    fn read_rest(&mut self, source: &str) -> Reading {
        let known = [&self.defined];
        let within = self.settled_to()..source.len();
        let mut reading = read(source, within, Known(&known), &mut self.given);
        self.settle(source, &mut reading);
        reading
    }

    /// Settles the blocks of `reading` that are closed, taking them out of it with what goes with them.
    fn settle(&mut self, source: &str, reading: &mut Reading) {
        let mut start = self.settled_to();
        let mut stretches = Vec::new();
        for ends in closed_lines(source, reading) {
            let blocks: Vec<Rc<Block>> = reading.blocks.drain(..ends.blocks).collect();
            let asked = reading.asked.extract_if(.., |asked| asked.at < ends.at);
            let stretch = Reading {
                asked: asked.collect(),
                blocks,
                ..Reading::default()
            };
            stretches.push((start..ends.at, ends.closed_by, stretch));
            start = ends.at;
        }
        let known = [&self.defined, &reading.defined];
        let known = Known(&known);
        let stretches: Vec<Settled> = stretches
            .into_iter()
            .map(|(within, closed_by, stretch)| {
                Settled::of(source, within, closed_by, stretch, known)
            })
            .collect();
        self.settled.extend(stretches);
        let defined = reading.defined.split_before(self.settled_to());
        self.defined.extend(defined);
    }
}

/// Where a stretch that settles ends, and how many blocks it holds.
struct Ends {
    at: usize,
    /// Where the lines end that say so.
    closed_by: usize,
    blocks: usize,
}

/// Where `reading` is cut into stretches that settle: after the last line of each block the next one closes for good, and the blank lines under it, which code left open in it holds.
fn closed_lines(source: &str, reading: &Reading) -> Vec<Ends> {
    let whole_lines = source.rfind('\n').map_or(0, |last| last + 1);
    let mut ends = Vec::new();
    let mut held = 0;
    for pair in reading.blocks.windows(2).take(reading.sound) {
        let [block, next] = pair else { continue };
        let closed_by = opened_by(next, source);
        if closed_by > whole_lines {
            break;
        }
        held += 1;
        if is_apart(next, source) {
            let closes = block.source.end;
            let line_end = source[closes..].find('\n');
            let under = line_end.map_or(source.len(), |line_end| closes + line_end + 1);
            let between = source.get(under..next.source.start).unwrap_or_default();
            let blank = between.split_inclusive('\n');
            let blank = blank.take_while(|line| line.ends_with('\n') && line.trim().is_empty());
            let at = under + blank.map(str::len).sum::<usize>();
            ends.push(Ends {
                at,
                closed_by,
                blocks: held,
            });
            held = 0;
        }
    }
    ends
}

/// Where the lines end that say `block` starts where it does: its first, and the second too of a table, or of words right under another block, which only the row that line may be keeps from going on with what is above.
fn opened_by(block: &Block, source: &str) -> usize {
    let lines = match block.kind {
        BlockKind::Table { .. } => 2,
        BlockKind::Words(_) if is_right_under(block, source) => 2,
        _ => 1,
    };
    let written = &source[block.source.start..];
    let mut ends = written.match_indices('\n').map(|(at, _)| at + 1);
    block.source.start + ends.nth(lines - 1).unwrap_or(written.len() + 1)
}

/// Whether the line above `block` is not blank.
fn is_right_under(block: &Block, source: &str) -> bool {
    let above = source[..block.source.start].rsplit_once('\n');
    let line = above.and_then(|(above, _)| above.rsplit('\n').next());
    line.is_some_and(|line| !line.trim().is_empty())
}

/// Whether `block` reads the same without what is above it, which a footnote that starts inside a line does not: another's label or its margin stands before it there.
fn is_apart(block: &Block, source: &str) -> bool {
    let above = &source[..block.source.start];
    !matches!(block.kind, BlockKind::Footnote { .. }) || above.is_empty() || above.ends_with('\n')
}

/// `block` settled, with all it holds.
fn settled(block: &Block) -> Rc<Block> {
    let all = |blocks: &Blocks| -> Blocks { blocks.iter().map(|block| settled(block)).collect() };
    let kind = match &block.kind {
        BlockKind::Quote { alert, blocks } => BlockKind::Quote {
            alert: *alert,
            blocks: all(blocks),
        },
        BlockKind::Footnote { label, blocks } => BlockKind::Footnote {
            label: label.clone(),
            blocks: all(blocks),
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
                    blocks: all(&item.blocks),
                    ..item.clone()
                })
                .collect(),
        },
        kind => kind.clone(),
    };
    Rc::new(Block {
        settled: true,
        kind,
        ..block.clone()
    })
}

#[cfg(test)]
#[path = "growth.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "growth.model.test.rs"]
mod model_tests;
