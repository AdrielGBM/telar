//! Markdown for Telar: a text drawn in the catalog's look, whole or as it arrives, and read into blocks an application can walk.
//!
//! [`markdown`] draws one:
//!
//! ```text
//! markdown source:$reply streaming:$arriving
//! ```
//!
//! [`MarkdownDocument`] is a text already read: paragraphs, titles, lists, quotes, tables, code, pictures and footnotes, each with the bytes it was read from. It says nothing of how it is drawn, so a table of contents, a search and a view of one's own read the same blocks:
//!
//! ```
//! use telar_markdown::MarkdownDocument;
//! use telar_markdown::document::BlockKind;
//!
//! let document = MarkdownDocument::parse("# Guide\n\nRead *this* first.\n\n## Setup");
//! let titles: Vec<&str> = document
//!     .blocks()
//!     .iter()
//!     .filter_map(|block| match &block.kind {
//!         BlockKind::Heading { words, .. } => Some(&*words.text),
//!         _ => None,
//!     })
//!     .collect();
//! assert_eq!(titles, ["Guide", "Setup"]);
//! ```
//!
//! An application depends on it beside `telar`:
//!
//! ```toml
//! # Cargo.toml
//! telar-markdown = "0.2.7"
//!
//! # telar.toml
//! [telar]
//! prelude = ["telar_markdown"]
//! ```
//!
//! **Keep this crate on the same version as `telar`.** Every kernel type it takes or returns is reached through the facade, so a mismatch resolves two copies of the kernel.

#![warn(rustdoc::broken_intra_doc_links)]
#![warn(missing_docs)]

pub mod document;
pub mod handed;
mod strings;

use std::rc::Rc;

use document::{Blocks, Growth, arriving};

/// A Markdown text read into blocks.
#[derive(Clone, Debug, Default)]
pub struct MarkdownDocument {
    read: Growth,
    /// The blocks of a text still arriving, where they are not just those read.
    arriving: Option<Blocks>,
}

/// Two documents are equal when their blocks are, whatever text each was read from before.
impl PartialEq for MarkdownDocument {
    fn eq(&self, other: &Self) -> bool {
        self.blocks() == other.blocks()
    }
}

impl Eq for MarkdownDocument {}

impl MarkdownDocument {
    /// Reads `source` whole. Any text is Markdown, so nothing is refused.
    pub fn parse(source: &str) -> Self {
        let mut document = Self::default();
        document.follow(source);
        document
    }

    /// Reads `source` in place of the text read before, for one that grows, as a reply being written does, or is edited. Its blocks are those [`parse`](Self::parse) reads.
    ///
    /// Only what may have changed is read again: of a text that grew, its last block and what defines something. A block still there keeps its [id](document::BlockId), and one nothing changed in is the same `Rc` as before.
    pub fn follow(&mut self, source: &str) {
        self.arriving = None;
        self.read.follow(source);
    }

    /// Reads `source`, the start of a text the rest of which is still arriving, as much of it as says by itself what it is, so a reader never sees a mark the next letters take away.
    ///
    /// Emphasis, strong and struck-through words, code and links that `source` leaves open in its last block read as if they ended with it, a link going nowhere yet. What may still be anything is held back: the marks that open a block with nothing after them, the marks and the bare address it ends in, a table until the row under its head, a picture until its address is whole. Once the text is whole, [`follow`](Self::follow) reads it as [`parse`](Self::parse) does; an id lasts from one to the other.
    pub fn stream(&mut self, source: &str) {
        let mut text = arriving::decided(source);
        self.read.follow(text);
        if arriving::ends_in_code(self.read.blocks()) {
            text = arriving::decided_code(source);
            self.read.follow(text);
        }
        let open = Rc::clone(self.read.blocks());
        let closed =
            arriving::last_words_start(text, &open).and_then(|start| arriving::closed(text, start));
        if let Some(closed) = closed {
            self.read.follow(&closed);
            if !arriving::is_closed_by(&open, self.read.blocks()) {
                self.read.follow(text);
            }
        }
        self.arriving = Some(arriving::ended_at(self.read.blocks(), text.len()));
    }

    /// Its blocks, in the order they are written, a footnote's where it is defined.
    pub fn blocks(&self) -> &Blocks {
        self.arriving.as_ref().unwrap_or_else(|| self.read.blocks())
    }
}

telar::rsx_modules!();
telar::library_previews!();

pub use view::drawing::MarkdownTokens;
pub use view::markdown::{MarkdownProps, markdown};

#[cfg(test)]
#[path = "view/markdown.test.rs"]
mod markdown_test;
