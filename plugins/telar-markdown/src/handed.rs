//! What an application's own pieces of a document are handed, to draw a link or a block of code in place of what [`markdown`](crate::markdown) draws.

use std::sync::Arc;

use telar::Destination;

use crate::document::Link;

/// A link drawn as a citation, among the words it stands for the source of.
#[derive(Clone, Debug, PartialEq)]
pub struct Citation {
    /// The link as it is written. That of a footnote's reference has the footnote's label for its address, `^label`.
    pub link: Link,
    /// Its words.
    pub words: Arc<str>,
    /// Its number, counted from one: citations of one address share theirs, and a footnote's reference has that of its note.
    pub number: usize,
    /// Where it goes: what the application opens, whatever the link says.
    pub destination: Destination,
    /// The host it goes to, as the network knows it, for one that goes to a page outside the application. Its words are whatever the text's author wrote, another host's name included, so this is what to show of a text that is not yours.
    pub site: Option<Arc<str>>,
}

impl Citation {
    /// What a copy takes in its place: its words, and nothing for a footnote's reference, as for any other.
    pub(crate) fn copied(&self) -> String {
        match self.link.address.starts_with(FOOTNOTE) {
            true => String::new(),
            false => self.words.to_string(),
        }
    }
}

/// What the address of a footnote's reference starts with, as it is written: no address of anything else does.
pub(crate) const FOOTNOTE: char = '^';

/// A block of code, which grows while its text arrives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeBlock {
    /// What follows its opening fence, the language first; empty for code set in by spaces.
    pub info: Arc<str>,
    /// The code, without the end of its last line.
    pub code: Arc<str>,
    /// Whether its closing fence was written: until then, more may come.
    pub closed: bool,
}
