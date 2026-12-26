//! What a reader is told of a document as it grows: each of its blocks once, when more text changes it no longer.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use telar::motion::Tickable;
use telar::{Announcement, RwSignal, signal};
use web_time::Instant;

use crate::document::{Block, BlockId, BlockKind, Blocks, Held, Words};
use crate::strings;
use crate::view::code_block::code_label;
use crate::view::outline::Outline;
use crate::view::quoted;

/// Says the blocks of a document that settle, those of one frame together: a live region holds one saying at a time, so another in the same frame would take the place of the one before.
pub(crate) struct Teller {
    told: RefCell<HashSet<BlockId>>,
    waiting: RefCell<Vec<String>>,
    has_started: Cell<bool>,
    speaks: RwSignal<bool>,
    said: RwSignal<Announcement>,
    ticker: u64,
}

impl Teller {
    pub(crate) fn new() -> Rc<Self> {
        Rc::new(Self {
            told: RefCell::default(),
            waiting: RefCell::default(),
            has_started: Cell::new(false),
            speaks: signal(false),
            said: signal(Announcement::default()),
            ticker: telar::motion::next_id(),
        })
    }

    /// Whether it says what the document gains, which a live region around the document would then say again.
    pub(crate) fn speaks(&self) -> bool {
        self.speaks.get()
    }

    pub(crate) fn said(&self) -> RwSignal<Announcement> {
        self.said
    }

    /// Says the blocks of `blocks` that settled since it was told of them last, which is all of them unless the text `is_arriving`. A text that is whole when it is first drawn is there to be read, so nothing of it is said.
    pub(crate) fn follow(self: &Rc<Self>, blocks: &Blocks, is_arriving: bool, outline: &Outline) {
        let was_there = !self.has_started.replace(true) && !is_arriving;
        let mut told = self.told.borrow_mut();
        let settled = blocks.iter().filter(|block| block.settled || !is_arriving);
        for block in settled {
            if told.insert(block.id) && !was_there {
                self.waiting.borrow_mut().extend(spoken(block, outline));
            }
        }
        if !self.is_settled() {
            self.speaks.set(true);
            let teller: Rc<dyn Tickable> = Rc::clone(self) as _;
            telar::motion::register(self.ticker, Rc::downgrade(&teller));
        }
    }
}

impl Tickable for Teller {
    fn tick(&self, _: Instant, _: f32) {
        let waiting = self.waiting.take();
        if !waiting.is_empty() {
            self.said.update(|said| said.say(joined(waiting)));
        }
    }

    fn is_settled(&self) -> bool {
        self.waiting.borrow().is_empty()
    }

    fn reducible(&self) -> bool {
        false
    }
}

/// What is heard of `block`: its words, and how much there is of code or a table rather than all of it. `None` for one that says nothing.
fn spoken(block: &Block, outline: &Outline) -> Option<String> {
    let said = match &block.kind {
        BlockKind::Words(words) | BlockKind::Heading { words, .. } => words_of(words),
        BlockKind::Code { info, code, .. } => strings::text_with(
            strings::CODE_SIZE,
            &[
                ("name", &code_label(info)),
                (
                    "lines",
                    &strings::counted(strings::LINES, code.split('\n').count()),
                ),
            ],
        ),
        BlockKind::Table { head, rows, .. } => strings::text_with(
            strings::TABLE_SIZE,
            &[
                ("columns", &strings::counted(strings::COLUMNS, head.len())),
                ("rows", &strings::counted(strings::ROWS, rows.len())),
            ],
        ),
        BlockKind::Quote { alert, blocks } => {
            let name = alert.map(|alert| quoted::name(Some(alert)));
            joined(name.into_iter().chain(all_spoken(blocks, outline)))
        }
        BlockKind::List { items, .. } => joined(
            items
                .iter()
                .flat_map(|item| all_spoken(&item.blocks, outline)),
        ),
        BlockKind::Footnote { label, blocks } => {
            let name = outline
                .number(label)
                .map(|number| strings::with_number(strings::FOOTNOTE, number));
            joined(name.into_iter().chain(all_spoken(blocks, outline)))
        }
        BlockKind::Picture(picture) => picture.description.to_string(),
        BlockKind::Rule => String::new(),
    };
    (!said.trim().is_empty()).then_some(said)
}

fn all_spoken<'a>(blocks: &'a Blocks, outline: &'a Outline) -> impl Iterator<Item = String> + 'a {
    blocks.iter().filter_map(|block| spoken(block, outline))
}

/// `words` without the labels of the footnotes they refer to.
fn words_of(words: &Words) -> String {
    let runs = words.runs.iter();
    runs.filter(|run| !matches!(run.held, Some(Held::Footnote(_))))
        .map(|run| &words.text[run.range.clone()])
        .collect()
}

/// `parts` one after another, a full stop after each that ends in none, so a reader pauses between them.
fn joined(parts: impl IntoIterator<Item = String>) -> String {
    let mut out = String::new();
    for part in parts {
        if !out.is_empty() {
            let is_open = out.ends_with(|last: char| last.is_alphanumeric());
            out.push_str(if is_open { ". " } else { " " });
        }
        out.push_str(part.trim());
    }
    out
}
