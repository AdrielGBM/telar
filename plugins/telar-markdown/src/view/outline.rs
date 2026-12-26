//! What a drawn document takes from all of its blocks at once: its footnotes, numbered in the order they are first referred to, and the names its titles are reached by.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::document::{Block, BlockId, BlockKind, Blocks, Held, Link, Words};

/// Where a footnote is first referred to: the words that do, and which of their runs.
#[derive(Clone, Debug, PartialEq)]
struct Reference {
    words: Arc<str>,
    run: usize,
}

/// A footnote as it is drawn at the end of the document, numbered by its place there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub(crate) id: BlockId,
    pub(crate) blocks: Blocks,
    first: Option<Reference>,
}

impl Note {
    /// Whether anything of the document refers to it, so there is a place to go back to.
    pub(crate) fn is_referred_to(&self) -> bool {
        self.first.is_some()
    }
}

/// The footnotes, the titles and the sources of a document.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Outline {
    pub(crate) notes: Vec<Note>,
    numbers: HashMap<Arc<str>, usize>,
    titles: HashMap<BlockId, Arc<str>>,
    cited: HashMap<Arc<str>, usize>,
}

impl Outline {
    /// The outline of `blocks`, its titles named where `names_titles`, with a number for each address a link that `is_cited`, told also what the titles are, goes to.
    pub(crate) fn of(
        blocks: &Blocks,
        names_titles: bool,
        is_cited: impl Fn(&Link, &Self) -> bool,
    ) -> Self {
        let mut outline = Self::default();
        let mut written: Vec<(Arc<str>, Rc<Block>)> = Vec::new();
        let mut taken: HashMap<String, usize> = HashMap::new();
        let mut said: Vec<Words> = Vec::new();
        each_block(blocks, &mut |block| match &block.kind {
            BlockKind::Footnote { label, .. } => {
                written.push((Arc::clone(label), Rc::clone(block)));
                false
            }
            BlockKind::Heading { words, .. } if names_titles => {
                let name = unused(slug(&words.text), &mut taken);
                outline.titles.insert(block.id, name.into());
                said.push(words.clone());
                true
            }
            kind => {
                said.extend(words_of(kind).cloned());
                true
            }
        });
        for words in &said {
            outline.refer(words, &written);
            outline.cite(words, &is_cited);
        }
        let mut read = 0;
        while let Some(note) = outline.notes.get(read) {
            let mut said = Vec::new();
            each_block(&Rc::clone(&note.blocks), &mut |block| {
                said.extend(words_of(&block.kind).cloned());
                true
            });
            for words in &said {
                outline.refer(words, &written);
                outline.cite(words, &is_cited);
            }
            read += 1;
        }
        for (label, block) in &written {
            if !outline.notes.iter().any(|note| note.id == block.id) {
                outline.add(label, block, None);
            }
        }
        outline
    }

    fn refer(&mut self, words: &Words, written: &[(Arc<str>, Rc<Block>)]) {
        for (run, said) in words.runs.iter().enumerate() {
            let Some(Held::Footnote(label)) = &said.held else {
                continue;
            };
            if self.numbers.contains_key(label) {
                continue;
            }
            if let Some((label, block)) = written.iter().find(|(named, _)| named == label) {
                let words = Arc::clone(&words.text);
                self.add(label, block, Some(Reference { words, run }));
            }
        }
    }

    fn cite(&mut self, words: &Words, is_cited: &impl Fn(&Link, &Self) -> bool) {
        for run in words.runs.iter() {
            let Some(Held::Link(link)) = &run.held else {
                continue;
            };
            if !self.cited.contains_key(&link.address) && is_cited(link, self) {
                let number = self.cited.len() + 1;
                self.cited.insert(Arc::clone(&link.address), number);
            }
        }
    }

    /// The number `link` is cited by, counted from one in the order the addresses are first cited.
    pub(crate) fn cited(&self, link: &Link) -> Option<usize> {
        self.cited.get(&link.address).copied()
    }

    fn add(&mut self, label: &Arc<str>, block: &Rc<Block>, first: Option<Reference>) {
        let BlockKind::Footnote { blocks, .. } = &block.kind else {
            return;
        };
        self.notes.push(Note {
            id: block.id,
            blocks: Rc::clone(blocks),
            first,
        });
        let number = self.notes.len();
        self.numbers.entry(Arc::clone(label)).or_insert(number);
    }

    /// The number the footnote of `label` is drawn with, counted from one.
    pub(crate) fn number(&self, label: &str) -> Option<usize> {
        self.numbers.get(label).copied()
    }

    /// Whether run `run` of `words` is where the note of `number` goes back to.
    pub(crate) fn goes_back_to(&self, number: usize, words: &Words, run: usize) -> bool {
        self.notes[number - 1]
            .first
            .as_ref()
            .is_some_and(|first| first.run == run && first.words == words.text)
    }

    /// What a link of the document reaches in `block`, or in a block it holds: the names of its titles, and the numbers of the footnotes that go back to its words.
    pub(crate) fn reached_in(&self, block: &Rc<Block>) -> (Vec<Arc<str>>, Vec<usize>) {
        let (mut titles, mut notes) = (Vec::new(), Vec::new());
        each_block(&Rc::from([Rc::clone(block)]), &mut |block| {
            titles.extend(self.title(block.id).cloned());
            for words in words_of(&block.kind) {
                let labels = words.runs.iter().map(|run| match &run.held {
                    Some(Held::Footnote(label)) => self.number(label),
                    _ => None,
                });
                let numbered = labels
                    .enumerate()
                    .filter_map(|(run, number)| Some((run, number?)));
                let first =
                    numbered.filter(|(run, number)| self.goes_back_to(*number, words, *run));
                notes.extend(first.map(|(_, number)| number));
            }
            true
        });
        (titles, notes)
    }

    /// The name the title `id` is reached by.
    pub(crate) fn title(&self, id: BlockId) -> Option<&Arc<str>> {
        self.titles.get(&id)
    }

    /// Whether a title of the document is reached by `name`.
    pub(crate) fn has_title(&self, name: &str) -> bool {
        self.titles.values().any(|title| &**title == name)
    }
}

/// Hands `see` each block in reading order, and what one holds after it where `see` answers true.
fn each_block(blocks: &Blocks, see: &mut impl FnMut(&Rc<Block>) -> bool) {
    for block in blocks.iter() {
        if !see(block) {
            continue;
        }
        match &block.kind {
            BlockKind::Quote { blocks, .. } => each_block(blocks, see),
            BlockKind::List { items, .. } => {
                for item in items.iter() {
                    each_block(&item.blocks, see);
                }
            }
            _ => {}
        }
    }
}

/// The words `kind` says itself, not those of the blocks it holds.
pub(crate) fn words_of(kind: &BlockKind) -> impl Iterator<Item = &Words> {
    let (one, head, rows) = match kind {
        BlockKind::Words(words) | BlockKind::Heading { words, .. } => (Some(words), None, None),
        BlockKind::Table { head, rows, .. } => (None, Some(head), Some(rows)),
        _ => (None, None, None),
    };
    let head = head.into_iter().flat_map(|head| head.iter());
    let rows = rows.into_iter().flat_map(|rows| rows.iter());
    one.into_iter()
        .chain(head)
        .chain(rows.flat_map(|row| row.cells.iter()))
}

/// `title` as the end of an address names it: in lower case, a hyphen for each space, and nothing but letters, figures, hyphens and underscores.
fn slug(title: &str) -> String {
    title
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|letter| match letter {
            ' ' => Some('-'),
            '-' | '_' => Some(letter),
            letter => letter.is_alphanumeric().then_some(letter),
        })
        .collect()
}

/// `name`, or with the number of the titles that took it before.
fn unused(name: String, taken: &mut HashMap<String, usize>) -> String {
    let before = taken.entry(name.clone()).or_insert(0);
    *before += 1;
    match *before {
        1 => name,
        times => format!("{name}-{}", times - 1),
    }
}

#[cfg(test)]
#[path = "outline.test.rs"]
mod tests;
