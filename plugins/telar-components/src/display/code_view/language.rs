//! The languages a [`code_view`](crate::code_view) colors: how one is read, the block's own among them, and how one is found by name.

use std::fmt;
use std::ops::{ControlFlow, Range};
use std::rc::Rc;

use telar::highlight::{SyntaxKind, SyntaxStep};

use crate::display::code_view::coloring::{Colored, Coloring};
use crate::display::code_view::listing::{CodeSpan, Reader, TokenKind};
use crate::display::code_view::terminal::Terminal;

/// Reads the tokens of a language, for a [`Grammar`] to color code with.
///
/// It is handed the whole code each time and says where in it reading may start again, so code that changes is read from the last such place before the change rather than from its start.
pub trait Highlighter: 'static {
    /// What reading has to remember between one place and the next: whether a string is still open, which language a block inside it is in. `()` for a language read the same from any place it names.
    type State: Clone + 'static;

    /// The names it goes by, a file's extension or what a fence of code says, the first the one shown. Matched ignoring ASCII case.
    fn names(&self) -> &[&str];

    /// What reading remembers at the start of the code.
    fn start(&self) -> Self::State;

    /// How many lines it reads a frame: as many as take it some 4 ms in a browser. A code of no more is colored as it is drawn; a longer one is drawn plain and colored that many lines at a time. Counted in lines, the same code is colored in the same frames on every target.
    fn lines_per_frame(&self) -> usize;

    /// Reads `code` from byte `at` in `state`, telling `out` each token in order and, as often as it can, a place reading may start again from. Ends with [`Reading::Continue`] at the end of the code; [`Tokens::resume`] answers [`Reading::Break`] when it has read enough, and `?` hands that back.
    ///
    /// It may also stop by itself, with [`Reading::Break`] after telling a place, and is read on from there the next frame. One with something costly to ready before it reads does a part of it, tells the place it was handed and stops, as many frames as that takes.
    fn read(
        &self,
        code: &str,
        at: usize,
        state: Self::State,
        out: &mut Tokens<Self::State>,
    ) -> Reading;
}

/// Whether a reading goes on, or was told that it has read enough. See [`Highlighter::read`].
pub type Reading = ControlFlow<()>;

/// What a [`Highlighter`] found in some code: its tokens, and the places reading may start again from.
#[derive(Clone, Debug, PartialEq)]
pub struct Tokens<State> {
    spans: Vec<CodeSpan>,
    places: Vec<(usize, State)>,
    /// The byte from which a place is far enough to stop at, `None` for a reading of all there is.
    enough: Option<usize>,
}

/// What one reading found: its tokens, the places it told, and where it stopped, `None` at the end of the code.
pub(crate) type Found<State> = (Vec<CodeSpan>, Vec<(usize, State)>, Option<(usize, State)>);

impl<State: Clone + 'static> Tokens<State> {
    /// What `highlighter` finds in the whole of `code`: what a block colors, and what a grammar's own tests compare. A token that overlaps one told before it, that runs past the end of the code or that splits a character is left out.
    pub fn of(highlighter: &impl Highlighter<State = State>, code: &str) -> Self {
        let mut read = Self {
            spans: Vec::new(),
            places: Vec::new(),
            enough: None,
        };
        let mut from = (0, highlighter.start());
        while let Reading::Break(()) = highlighter.read(code, from.0, from.1, &mut read) {
            let Some(stopped) = read.places.last() else {
                break;
            };
            from = stopped.clone();
        }
        read.keep_fitting(code, 0);
        read
    }

    /// What `highlighter` finds in `code` from byte `at` in `state`, stopping at the first place it tells from byte `enough` on.
    pub(crate) fn read(
        highlighter: &impl Highlighter<State = State>,
        code: &str,
        at: usize,
        state: State,
        enough: Option<usize>,
    ) -> Found<State> {
        let mut read = Self {
            spans: Vec::new(),
            places: Vec::new(),
            enough,
        };
        let stopped = match highlighter.read(code, at, state, &mut read) {
            Reading::Break(()) => read.places.last().cloned(),
            Reading::Continue(()) => None,
        };
        read.keep_fitting(code, at);
        (read.spans, read.places, stopped)
    }

    /// Leaves out the tokens that start before `from` or before one told earlier ends, that run past the end of `code` or that split a character.
    fn keep_fitting(&mut self, code: &str, from: usize) {
        let mut colored = from;
        self.spans.retain(|span| {
            let fits = span.range.start >= colored
                && span.range.start < span.range.end
                && code.is_char_boundary(span.range.start)
                && code.is_char_boundary(span.range.end);
            if fits {
                colored = span.range.end;
            }
            fits
        });
    }

    /// Tells the token at `range` of the code.
    pub fn token(&mut self, range: Range<usize>, kind: TokenKind) {
        self.spans.push(CodeSpan::new(range, kind));
    }

    /// Tells that reading may start again from byte `at` in `state` and find the rest just the same, whatever comes to be written below the line `at` is on, and is answered whether to read on now.
    pub fn resume(&mut self, at: usize, state: State) -> Reading {
        self.places.push((at, state));
        match self.enough.is_some_and(|enough| at >= enough) {
            true => Reading::Break(()),
            false => Reading::Continue(()),
        }
    }

    /// The tokens, in order.
    pub fn spans(&self) -> &[CodeSpan] {
        &self.spans
    }

    /// The places reading may start again from, in order.
    pub fn places(&self) -> &[(usize, State)] {
        &self.places
    }
}

/// A [`Highlighter`] with its state put away, or what draws a code otherwise than as it is written, so languages of every kind are held alike.
trait Readable {
    fn names(&self) -> &[&str];
    fn reader(self: Rc<Self>) -> Reader;
}

impl<H: Highlighter> Readable for H {
    fn names(&self) -> &[&str] {
        Highlighter::names(self)
    }

    fn reader(self: Rc<Self>) -> Reader {
        let coloring: Box<dyn Coloring> = Box::new(Colored::new(self));
        Reader::Grammar(coloring)
    }
}

impl Readable for Terminal {
    fn names(&self) -> &[&str] {
        &["ansi"]
    }

    fn reader(self: Rc<Self>) -> Reader {
        Terminal::reader()
    }
}

/// A language that is not one a block reads by itself, handed to it as [`CodeLanguage::Grammar`]: an application's own, a plugin's, or [a terminal's output](Self::terminal). Only an application that names one carries what reads it. A clone is the same grammar; two made apart never are.
#[derive(Clone)]
pub struct Grammar(Rc<dyn Readable>);

impl Grammar {
    /// The language `highlighter` reads.
    pub fn new(highlighter: impl Highlighter) -> Self {
        Self(Rc::new(highlighter))
    }

    /// What a program wrote to a terminal, its escapes and all: a build log, a command's output, a fence named `ansi`.
    ///
    /// Its colors and styles are drawn, the sixteen a terminal names in [`CodeViewTokens`](crate::CodeViewTokens)'s, each held to what reads on its ground; a link it writes is one; what rewrites a line, as a progress bar does, leaves the line it ends as; and no other escape is drawn or does anything, a title or a clipboard it would set included. Only the words are heard, selected and copied, and [`spans`](crate::CodeViewProps::spans), [`notes`](crate::CodeViewProps::notes) and [`line_marks`](crate::CodeViewProps::line_marks) are of them, as drawn.
    pub fn terminal() -> Self {
        Self(Rc::new(Terminal))
    }

    /// The names it goes by, the first the one shown.
    pub fn names(&self) -> &[&str] {
        self.0.names()
    }
}

impl PartialEq for Grammar {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Grammar {}

impl fmt::Debug for Grammar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Grammar").field(&self.names()).finish()
    }
}

/// The language a block's code is written in, which colors its tokens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CodeLanguage {
    /// No language: only the runs a caller marks are colored.
    #[default]
    Plain,
    /// Rust.
    Rust,
    /// A `.rsx` file: its markup and the Rust it holds.
    Rsx,
    /// A language the block does not read by itself.
    Grammar(Grammar),
}

impl CodeLanguage {
    /// The language of the file at `path`, by its extension, of the ones a block reads by itself; [`Plain`](Self::Plain) for one it does not know. [`Grammars::of_path`] knows an application's too.
    pub fn of_path(path: &str) -> Self {
        Grammars::default().of_path(path)
    }

    /// What draws a code in this language, with none of it read.
    pub(crate) fn reader(&self) -> Reader {
        match self {
            Self::Plain => Reader::Plain,
            Self::Rust => Rc::new(RUST).reader(),
            Self::Rsx => Rc::new(RSX).reader(),
            Self::Grammar(grammar) => Rc::clone(&grammar.0).reader(),
        }
    }

    fn goes_by(&self, name: &str) -> bool {
        let names = match self {
            Self::Plain => return false,
            Self::Rust => Highlighter::names(&RUST),
            Self::Rsx => Highlighter::names(&RSX),
            Self::Grammar(grammar) => grammar.names(),
        };
        names.iter().any(|known| known.eq_ignore_ascii_case(name))
    }
}

/// The languages an application colors, found by the names they go by: the ones a block reads by itself, and those [added](Self::with).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grammars(Vec<CodeLanguage>);

impl Default for Grammars {
    fn default() -> Self {
        Self(vec![CodeLanguage::Rust, CodeLanguage::Rsx])
    }
}

impl Grammars {
    /// These languages and `grammar`, which is found first by a name another of them also goes by.
    pub fn with(mut self, grammar: Grammar) -> Self {
        self.0.push(CodeLanguage::Grammar(grammar));
        self
    }

    /// The language that goes by `name`, ignoring ASCII case; [`CodeLanguage::Plain`] where none does.
    pub fn find(&self, name: &str) -> CodeLanguage {
        self.0
            .iter()
            .rfind(|language| language.goes_by(name))
            .cloned()
            .unwrap_or_default()
    }

    /// The language of the file at `path`, by its extension; [`CodeLanguage::Plain`] where none goes by it.
    pub fn of_path(&self, path: &str) -> CodeLanguage {
        std::path::Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .map_or(CodeLanguage::Plain, |extension| self.find(extension))
    }
}

/// How `telar` reads one of its own sources from a place on.
type Read = fn(&str, usize, &mut SyntaxStep<'_>) -> ControlFlow<()>;

/// A source of Telar's own, as its editor reads it.
struct OwnSource {
    names: &'static [&'static str],
    read: Read,
}

const RUST: OwnSource = OwnSource {
    names: &["rust", "rs"],
    read: telar::highlight::read_rust,
};

const RSX: OwnSource = OwnSource {
    names: &["rsx"],
    read: telar::highlight::read_rsx,
};

impl Highlighter for OwnSource {
    type State = ();

    fn names(&self) -> &[&str] {
        self.names
    }

    fn start(&self) {}

    fn lines_per_frame(&self) -> usize {
        2_000
    }

    fn read(&self, code: &str, at: usize, (): (), out: &mut Tokens<()>) -> Reading {
        (self.read)(code, at, &mut |found, at| {
            for (range, kind) in found {
                out.token(range.clone(), token_kind(*kind));
            }
            out.resume(at, ())
        })
    }
}

fn token_kind(kind: SyntaxKind) -> TokenKind {
    match kind {
        SyntaxKind::Header => TokenKind::Section,
        SyntaxKind::Tag => TokenKind::Tag,
        SyntaxKind::ControlFlow | SyntaxKind::Keyword => TokenKind::Keyword,
        SyntaxKind::Attribute => TokenKind::Attribute,
        SyntaxKind::String => TokenKind::String,
        SyntaxKind::Number => TokenKind::Number,
        SyntaxKind::Read => TokenKind::Reactive,
        SyntaxKind::Class => TokenKind::Class,
        SyntaxKind::Comment => TokenKind::Comment,
        SyntaxKind::Type => TokenKind::Type,
        SyntaxKind::Function => TokenKind::Function,
    }
}

#[cfg(test)]
#[path = "language.test.rs"]
mod tests;
