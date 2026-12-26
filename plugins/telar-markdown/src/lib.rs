//! Markdown for Telar: a text read into blocks an application can walk.
//!
//! [`MarkdownDocument`] is a text already read: paragraphs, titles, lists, quotes, tables, code, pictures and footnotes, each with the bytes it was read from. It is drawn by nothing here, so a table of contents, a search and a view of one's own read the same blocks:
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
//! telar-markdown = "0.2.4"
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

use document::Blocks;

/// A Markdown text read into blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownDocument {
    blocks: Blocks,
}

impl MarkdownDocument {
    /// Reads `source` whole. Any text is Markdown, so nothing is refused.
    pub fn parse(source: &str) -> Self {
        Self {
            blocks: document::read(source),
        }
    }

    /// Its blocks, in the order they are written, a footnote's where it is defined.
    pub fn blocks(&self) -> &Blocks {
        &self.blocks
    }
}

telar::rsx_modules!();
telar::library_previews!();
