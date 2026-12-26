//! Markdown read into blocks an application can walk: what [`MarkdownDocument`](crate::MarkdownDocument) holds.
//!
//! It is CommonMark with tables, task lists, strike-through, footnotes, alerts and bare addresses as links, and nothing of it is drawn here: a table of contents, a search or a view of one's own reads the same blocks.
//!
//! - **Raw HTML is words**, shown as it is written and never interpreted, so nothing in a text somebody else wrote is hidden from its reader. Two exceptions with one plain meaning: `<br>` breaks the line, and a comment is left out.
//! - **An address is as it is written.** [`Link::uri`] gives the [`Uri`] it is, where it is one: a relative path, or an address no application may open, has none.
//! - **A deep nesting ends.** Lists and quotes past [`MAX_NESTING`] levels are read as plain words, so no text can exhaust the stack of what walks it.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use telar::{HeadingLevel, Uri};

pub(crate) mod arriving;
mod bare_links;
mod carry;
mod emphasis;
mod growth;
mod names;
mod reader;
mod words;

pub(crate) use growth::Growth;

/// How many lists, quotes and footnotes may stand one inside another before the next is read as plain words.
pub const MAX_NESTING: usize = 16;

/// Blocks in reading order, each shared, so a copy of a document costs nothing and two copies of one block are told equal without reading it.
pub type Blocks = Rc<[Rc<Block>]>;

/// Which block of a document a block is, unlike every other block, item and row of it. The document [followed](crate::MarkdownDocument::follow) as its text changes gives a block that is still there the id it had, and no other block the id of one that went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(u64);

/// One block of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Which block it is.
    pub id: BlockId,
    /// The bytes of the Markdown it was read from.
    pub source: Range<usize>,
    /// Whether more text written after what was read changes it no longer, but for the definition of a name it uses, as `[this]` is one of a link. The last block of a text is not settled, nor what it holds: a text that is whole has nothing more to wait for.
    pub settled: bool,
    /// What it is, and what it holds.
    pub kind: BlockKind,
}

/// What a [`Block`] is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    /// A paragraph, or HTML shown as it is written.
    Words(Words),
    /// A title.
    Heading {
        /// Its level as it is written: one for `#`.
        level: HeadingLevel,
        /// Its words.
        words: Words,
    },
    /// A block of code.
    Code {
        /// What follows the opening fence, the language first; empty for code set in by spaces.
        info: Arc<str>,
        /// The code, without the end of its last line.
        code: Arc<str>,
        /// Whether its closing fence was written.
        closed: bool,
    },
    /// A quote.
    Quote {
        /// The alert it is, for a quote whose first line says so, as `[!NOTE]` does.
        alert: Option<Alert>,
        /// What it quotes.
        blocks: Blocks,
    },
    /// A list.
    List {
        /// The number of its first item, for a list that is numbered.
        first: Option<u64>,
        /// Whether its items stand apart, as those written with an empty line between them do.
        loose: bool,
        /// Its items.
        items: Rc<[Item]>,
    },
    /// A table.
    Table {
        /// How the cells of each column are aligned, where the table says it.
        columns: Rc<[Option<CellAlign>]>,
        /// The cell that heads each column.
        head: Rc<[Words]>,
        /// The rows under the head, each with a cell for every column.
        rows: Rc<[Row]>,
    },
    /// A picture alone in its paragraph.
    Picture(Picture),
    /// What a footnote says, where it is written.
    Footnote {
        /// The label a [`Held::Footnote`] refers to it by.
        label: Arc<str>,
        /// What it says.
        blocks: Blocks,
    },
    /// A line across, setting apart what comes before it and after.
    Rule,
}

/// What a quote warns its reader of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alert {
    /// Worth knowing, even at a glance.
    Note,
    /// Advice for doing it better.
    Tip,
    /// What the reader needs to know to succeed.
    Important,
    /// What needs attention at once, to avoid trouble.
    Warning,
    /// What an action risks.
    Caution,
}

/// One item of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Which item it is.
    pub id: BlockId,
    /// The bytes of the Markdown it was read from, its marker included.
    pub source: Range<usize>,
    /// The box to tick, for an item that has one.
    pub task: Option<TaskMarker>,
    /// What it holds.
    pub blocks: Blocks,
}

/// The box to tick of an item, `[ ]` or `[x]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskMarker {
    /// Whether it is ticked.
    pub checked: bool,
    /// The bytes of the Markdown that are the marker, brackets included, for a caller that ticks it.
    pub source: Range<usize>,
}

/// How the cells of a column are aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellAlign {
    /// To the left.
    Left,
    /// To the center.
    Center,
    /// To the right.
    Right,
}

/// One row of a table, under its head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Which row it is.
    pub id: BlockId,
    /// The bytes of the Markdown it was read from.
    pub source: Range<usize>,
    /// Its cells, one for each column.
    pub cells: Rc<[Words]>,
}

/// The words of a block, with what sets some of them apart. A line broken on purpose is a `\n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// The words, without the marks they are written with.
    pub text: Arc<str>,
    /// The text cut wherever its marks or what it holds change, in order and covering all of it.
    pub runs: Rc<[Run]>,
}

/// A stretch of [`Words`] marked alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// The bytes of the text it covers: none for a picture nobody described.
    pub range: Range<usize>,
    /// How it is marked.
    pub marks: Marks,
    /// What it is besides words.
    pub held: Option<Held>,
}

/// How words are marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Marks {
    /// Stressed, as `*this*` is.
    pub emphasis: bool,
    /// Important, as `**this**` is.
    pub strong: bool,
    /// Struck through, as `~~this~~` is.
    pub strikethrough: bool,
    /// Code, as `` `this` `` is.
    pub code: bool,
}

/// What a [`Run`] is besides words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    /// Words that go somewhere.
    Link(Link),
    /// A picture among the words, its run the words that describe it.
    Picture(Picture),
    /// A reference to the footnote of this label, which is what its run reads.
    Footnote(Arc<str>),
}

/// Where words go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The address, as it is written.
    pub address: Arc<str>,
    /// What is said of it besides its words, where something is.
    pub title: Option<Arc<str>>,
}

impl Link {
    /// The address as a [`Uri`]: `None` for one relative to something else, and for one no application may open. A letter an address cannot carry is written as its bytes, as a browser does.
    pub fn uri(&self) -> Option<Uri> {
        uri_of(&self.address)
    }
}

/// A picture, described and not fetched: whoever draws it says whether it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Its address, as it is written.
    pub address: Arc<str>,
    /// The words that describe it, empty where nobody did.
    pub description: Arc<str>,
    /// What is said of it besides, where something is.
    pub title: Option<Arc<str>>,
    /// Where it goes, for a picture that is a link.
    pub link: Option<Link>,
}

impl Picture {
    /// The address as a [`Uri`], as [`Link::uri`] gives it.
    pub fn uri(&self) -> Option<Uri> {
        uri_of(&self.address)
    }
}

fn uri_of(address: &str) -> Option<Uri> {
    let mut written = String::with_capacity(address.len());
    for letter in address.chars() {
        if letter.is_ascii() && !letter.is_whitespace() && !letter.is_control() {
            written.push(letter);
            continue;
        }
        for byte in letter.encode_utf8(&mut [0; 4]).bytes() {
            written.push_str(&format!("%{byte:02X}"));
        }
    }
    Uri::parse(&written).ok()
}

#[cfg(test)]
#[path = "mod.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "document.model.test.rs"]
mod model_tests;

#[cfg(test)]
#[path = "hostile.test.rs"]
mod hostile_tests;
