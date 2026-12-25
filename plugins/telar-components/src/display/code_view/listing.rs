//! What a [`code_view`](crate::code_view) draws, row by row: each line of the code as it is drawn, the runs its caller marked or its language colors, and the messages its marks carry on rows of their own.

use std::cell::RefCell;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::ops::{Deref, Range};
use std::rc::Rc;

use telar::focus::SetPosition;
use telar::highlight::{Highlight, SyntaxKind};
use telar::{
    Color, Declared, DecorationStyle, FontStyle, Memo, Paint, Span, Tone, memo, use_theme_tokens,
};

use crate::display::code_view::code_view::CodeViewTokens;
use crate::shared::{self, Wash};

const TAB_WIDTH: usize = 4;

/// What a run of source is, as far as its color goes: what a [`CodeLanguage`] says of it, or what a caller marked it as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TokenKind {
    #[default]
    /// Text with no kind of its own, drawn as the theme draws code by default.
    Plain,
    /// A reserved word of the language, a `.rsx` view's `if`, `for` and the like among them.
    Keyword,
    /// The name of a type.
    Type,
    /// The name of a function or method.
    Function,
    /// A string literal.
    String,
    /// A numeric literal.
    Number,
    /// A comment.
    Comment,
    /// Punctuation and operators.
    Punctuation,
    /// An attribute or annotation: a markup attribute's key, a Rust `#[…]`.
    Attribute,
    /// The tag a markup element opens with.
    Tag,
    /// A read of reactive state, such as a `.rsx` `$count`.
    Reactive,
    /// A style class, such as a `.rsx` `@card`.
    Class,
    /// The header that opens a section of a file, such as a `.rsx` `[view]`.
    Section,
}

/// The language a block's code is written in, which colors its tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CodeLanguage {
    /// No language: only the runs a caller marks are colored.
    #[default]
    Plain,
    /// Rust.
    Rust,
    /// A `.rsx` file: its markup and the Rust it holds.
    Rsx,
}

impl CodeLanguage {
    /// The language of the file at `path`, by its extension, [`Plain`](Self::Plain) for one it does not know.
    pub fn of_path(path: &str) -> Self {
        match std::path::Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
        {
            Some("rsx") => Self::Rsx,
            Some("rs") => Self::Rust,
            _ => Self::Plain,
        }
    }

    /// The runs of `code` this language colors, by byte range of `code`.
    pub(crate) fn spans(self, code: &str) -> Vec<CodeSpan> {
        let highlights = match self {
            Self::Plain => return Vec::new(),
            Self::Rust => telar::highlight::highlight_rust(code),
            Self::Rsx => telar::highlight::highlight_rsx(code),
        };
        let starts = line_starts(code);
        highlights
            .into_iter()
            .map(|Highlight { line, bytes, kind }| {
                let start = starts[line as usize];
                CodeSpan::new(start + bytes.start..start + bytes.end, token_kind(kind))
            })
            .collect()
    }
}

/// Where each line of `code` starts, as [`str::lines`] splits it.
fn line_starts(code: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(code.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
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

/// A run of the code, by byte range, and what kind of token it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CodeSpan {
    /// The bytes of the code the run covers.
    pub range: Range<usize>,
    /// What kind of token the run is.
    pub kind: TokenKind,
}

impl CodeSpan {
    /// A run covering `range` of the code, of the given `kind`.
    pub fn new(range: Range<usize>, kind: TokenKind) -> Self {
        Self { range, kind }
    }
}

/// What a caller's palette restyles a kind of token with.
pub type TokenStyler = Rc<dyn Fn(TokenKind) -> Declared>;

/// How a whole line is set apart: washed in a tone to call it out, or as a line a change added or removed, which also carries a `+` or `−` beside its number and is heard as added or removed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineMark {
    /// The line washed in the given tone, with no sign beside its number.
    Highlight(Tone),
    /// A line a change added, in the success tone, with a `+` beside its number.
    Added,
    /// A line a change removed, in the danger tone, with a `−` beside its number.
    Removed,
}

impl LineMark {
    pub(crate) fn tone(self) -> Tone {
        match self {
            LineMark::Highlight(tone) => tone,
            LineMark::Added => Tone::Success,
            LineMark::Removed => Tone::Danger,
        }
    }

    /// The sign drawn beside the line's number, for a mark that is a change.
    pub(crate) fn sign(self) -> Option<&'static str> {
        match self {
            LineMark::Highlight(_) => None,
            LineMark::Added => Some("+"),
            LineMark::Removed => Some("\u{2212}"),
        }
    }
}

/// What is said about a stretch of one line, as a compiler points at it: the line, numbered as the block numbers it, and the columns, counted from 1 in characters of the line as written (a tab is one), the end not included. Drawn with a wavy underline in its `tone`, and its message, if any, on a row of its own under the line.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeNote {
    /// The line it points at, numbered as the block numbers its lines.
    pub line: u32,
    /// The columns it covers, counted from 1, the end not included.
    pub columns: Range<u32>,
    /// The tone of its underline.
    pub tone: Tone,
    /// What is said about the stretch, drawn on a row of its own under the line. `None` draws only the underline.
    pub message: Option<String>,
}

impl CodeNote {
    /// A note in the danger tone with no message.
    pub fn new(line: u32, columns: Range<u32>) -> Self {
        Self {
            line,
            columns,
            tone: Tone::Danger,
            message: None,
        }
    }

    /// Sets the tone of the underline.
    pub fn tone(mut self, tone: impl Into<Tone>) -> Self {
        self.tone = tone.into();
        self
    }

    /// Sets the message drawn under the line.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// The theme's style for each kind of token, its color from [`CodeViewTokens`].
pub(crate) fn theme_token_style(kind: TokenKind) -> Declared {
    let tokens = CodeViewTokens::current();
    let color = match kind {
        TokenKind::Plain => return Declared::default(),
        TokenKind::Keyword => tokens.keyword(),
        TokenKind::Type => tokens.type_name(),
        TokenKind::Function => tokens.function(),
        TokenKind::String => tokens.string(),
        TokenKind::Number => tokens.number(),
        TokenKind::Comment => tokens.comment(),
        TokenKind::Punctuation => tokens.punctuation(),
        TokenKind::Attribute => tokens.attribute(),
        TokenKind::Tag => tokens.tag(),
        TokenKind::Reactive => tokens.reactive(),
        TokenKind::Class => tokens.class(),
        TokenKind::Section => tokens.section(),
    };
    let declared = Declared::default().with_color(color);
    match kind {
        TokenKind::Keyword | TokenKind::Function | TokenKind::Section => {
            declared.with_font_weight(shared::strong_weight())
        }
        TokenKind::Comment => declared.with_font_style(FontStyle::Italic),
        _ => declared,
    }
}

/// The color a kind of token is drawn in when the theme names none, for the mode in force: every one reads at 4.5:1 on the block's quiet ground in its mode, before a row takes it toward the ink its own ground needs.
pub(crate) fn default_token_color(kind: TokenKind) -> Color {
    let (light, dark) = match kind {
        TokenKind::Plain | TokenKind::Function => return use_theme_tokens().ink(),
        TokenKind::Punctuation => return use_theme_tokens().muted(),
        TokenKind::Keyword => ([0.60, 0.13, 0.60], [0.80, 0.55, 0.95]),
        TokenKind::Type => ([0.45, 0.40, 0.0], [0.90, 0.85, 0.45]),
        TokenKind::String => ([0.10, 0.45, 0.20], [0.55, 0.85, 0.55]),
        TokenKind::Number => ([0.75, 0.25, 0.10], [1.0, 0.60, 0.45]),
        TokenKind::Comment => ([0.40, 0.42, 0.45], [0.58, 0.60, 0.64]),
        TokenKind::Attribute => ([0.55, 0.30, 0.05], [0.90, 0.70, 0.45]),
        TokenKind::Tag => ([0.10, 0.35, 0.75], [0.45, 0.70, 1.0]),
        TokenKind::Reactive => ([0.0, 0.42, 0.55], [0.40, 0.85, 0.85]),
        TokenKind::Class => ([0.70, 0.15, 0.40], [0.95, 0.55, 0.75]),
        TokenKind::Section => ([0.35, 0.20, 0.70], [0.70, 0.65, 1.0]),
    };
    let [r, g, b] = if telar::use_dark() { dark } else { light };
    Color::rgba(r, g, b, 1.0)
}

/// One row of the block: a line of the code, or the message a mark on the line above carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    /// The line's number, `None` on a message's row.
    pub number: Option<u32>,
    /// How the line is set apart; a message's row continues its line's.
    pub line: Option<LineMark>,
    /// The text as drawn: tabs set out as spaces, and a message indented to the column its mark starts at.
    pub text: String,
    /// Runs of `text` by kind of token.
    pub tokens: Vec<(Range<usize>, TokenKind)>,
    /// Runs of `text` a mark underlines, in its tone.
    pub marked: Vec<(Range<usize>, Tone)>,
    /// The tone a message's row is written in.
    pub message: Option<Tone>,
}

/// A row the listing and whoever draws it hold alike, so one that did not change is told from its pointer.
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedRow(Rc<Row>);

impl PartialEq for SharedRow {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Deref for SharedRow {
    type Target = Row;

    fn deref(&self) -> &Row {
        &self.0
    }
}

/// What a block is handed to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Written {
    pub code: String,
    /// The runs its caller marked, which color their text over `tokens`.
    pub spans: Vec<CodeSpan>,
    /// The runs its language colors.
    pub tokens: Vec<CodeSpan>,
    pub notes: Vec<CodeNote>,
    pub line_marks: Vec<(u32, LineMark)>,
}

impl Written {
    /// The runs that lie in the code and start and end between its characters, in the order they win in.
    fn runs(&self) -> impl Iterator<Item = &CodeSpan> {
        self.spans
            .iter()
            .chain(&self.tokens)
            .filter(|span| self.holds(span))
    }

    fn holds(&self, span: &CodeSpan) -> bool {
        span.range.start < span.range.end
            && span.range.end <= self.code.len()
            && self.code.is_char_boundary(span.range.start)
            && self.code.is_char_boundary(span.range.end)
    }
}

/// The rows a block draws, numbered from its first line: one per line of the code, a closing newline dropped and a carriage return before a newline left out, followed by a row for each message a note on it carries, in the order of their columns.
///
/// Told again what the block is handed, it keeps the rows of every line above the first that differs, so code that grows costs what was added to it.
pub(crate) struct Listing {
    first_line: u32,
    written: Written,
    /// Where each line of the code starts, the empty one after a closing newline included.
    starts: Vec<usize>,
    /// The row each line drawn starts at.
    first_rows: Vec<usize>,
    rows: Vec<Listed>,
}

/// A row, with what the rows down to it come to, which stands however many after it are taken off.
struct Listed {
    row: SharedRow,
    characters: usize,
    /// The index of the row of the most characters, down to this one.
    widest: usize,
    /// Whether a row down to this one carries a sign.
    signed: bool,
}

impl Listing {
    pub(crate) fn new(first_line: u32) -> Self {
        Self {
            first_line,
            written: Written::default(),
            starts: vec![0],
            first_rows: Vec::new(),
            rows: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn row(&self, index: usize) -> Option<&SharedRow> {
        self.rows.get(index).map(|listed| &listed.row)
    }

    /// The row of the most characters.
    pub(crate) fn widest(&self) -> Option<&SharedRow> {
        self.row(self.rows.last()?.widest)
    }

    /// Whether any row carries a sign.
    pub(crate) fn is_signed(&self) -> bool {
        self.rows.last().is_some_and(|last| last.signed)
    }

    /// The number of the last line.
    pub(crate) fn last_number(&self) -> u32 {
        self.first_line + self.first_rows.len().max(1) as u32 - 1
    }

    /// Brings the rows in line with `now`, building again those from the first line it changes on.
    pub(crate) fn follow(&mut self, now: Written) {
        let same = shared_start(&self.written.code, &now.code);
        let line = match self.rows.is_empty() {
            true => 0,
            false => match self.first_line_changed(&now, same) {
                Some(line) => line,
                None => return,
            },
        };
        self.starts
            .truncate(self.starts.partition_point(|&start| start <= same));
        self.starts.extend(
            now.code.as_bytes()[same..]
                .iter()
                .enumerate()
                .filter(|(_, byte)| **byte == b'\n')
                .map(|(at, _)| same + at + 1),
        );
        self.written = now;
        let kept = self
            .first_rows
            .get(line)
            .copied()
            .unwrap_or(self.rows.len());
        self.rows.truncate(kept);
        self.first_rows.truncate(line);
        self.build_from(self.first_rows.len());
    }

    /// The first line, counted from none, that `now` draws otherwise than what is listed, its code the same up to the byte `same`.
    fn first_line_changed(&self, now: &Written, same: usize) -> Option<usize> {
        let was = &self.written;
        let recoded = (was.code.len() != same || now.code.len() != same).then_some(same);
        let start = |span: &CodeSpan| span.range.start;
        // A run past the end of the code is left out until the code reaches it.
        let revalued = recoded.and_then(|same| {
            now.spans
                .iter()
                .chain(&now.tokens)
                .filter(|span| span.range.end > same && was.holds(span) != now.holds(span))
                .map(start)
                .min()
        });
        let byte = [
            recoded,
            revalued,
            first_changed(&was.spans, &now.spans, start),
            first_changed(&was.tokens, &now.tokens, start),
        ]
        .into_iter()
        .flatten()
        .min();
        let line_at = |byte: usize| self.starts.partition_point(|&start| start <= byte) - 1;
        let numbered = [
            first_changed(&was.notes, &now.notes, |note| note.line),
            first_changed(&was.line_marks, &now.line_marks, |(line, _)| *line),
        ]
        .into_iter()
        .flatten()
        .min();
        let line_of = |number: u32| number.saturating_sub(self.first_line) as usize;
        [byte.map(line_at), numbered.map(line_of)]
            .into_iter()
            .flatten()
            .min()
    }

    /// Adds the rows of every line from `line` on.
    fn build_from(&mut self, line: usize) {
        let written = std::mem::take(&mut self.written);
        let lines = match written.code.ends_with('\n') {
            true => self.starts.len() - 1,
            false => self.starts.len(),
        };
        let from = self.starts.get(line).copied().unwrap_or(written.code.len());
        // In the order they win in, so where two runs cover the same text the earlier one colors it.
        let runs: Vec<&CodeSpan> = written.runs().filter(|run| run.range.end > from).collect();
        let mut by_start: Vec<usize> = (0..runs.len()).collect();
        by_start.sort_by_key(|&at| runs[at].range.start);
        let mut unopened = by_start.into_iter().peekable();
        let mut open: Vec<usize> = Vec::new();
        let marks: HashMap<u32, LineMark> = written.line_marks.iter().copied().collect();
        let mut notes: HashMap<u32, Vec<&CodeNote>> = HashMap::new();
        for note in &written.notes {
            notes.entry(note.line).or_default().push(note);
        }
        for index in line..lines {
            let start = self.starts[index];
            let next = self.starts.get(index + 1).map(|next| next - 1);
            let line = &written.code[start..next.unwrap_or(written.code.len())];
            let line = line.strip_suffix('\r').unwrap_or(line);
            let end = start + line.len();
            while let Some(at) = unopened.next_if(|&at| runs[at].range.start < end) {
                open.push(at);
            }
            open.retain(|&at| runs[at].range.end > start);
            open.sort_unstable();
            let covering = open.iter().map(|&at| runs[at]).filter_map(|run| {
                let covered = run.range.start.max(start)..run.range.end.min(end);
                (covered.start < covered.end)
                    .then(|| (covered.start - start..covered.end - start, run.kind))
            });
            let number = self.first_line + index as u32;
            self.first_rows.push(self.rows.len());
            for row in line_rows(
                line,
                covering,
                notes.get(&number).map_or(&[], Vec::as_slice),
                number,
                marks.get(&number).copied(),
            ) {
                self.push(row);
            }
        }
        self.written = written;
    }

    fn push(&mut self, row: Row) {
        let characters = row.text.chars().count();
        let signed = row.line.and_then(LineMark::sign).is_some();
        let index = self.rows.len();
        let listed = match self.rows.last() {
            Some(above) => Listed {
                widest: match characters >= self.rows[above.widest].characters {
                    true => index,
                    false => above.widest,
                },
                signed: signed || above.signed,
                characters,
                row: SharedRow(Rc::new(row)),
            },
            None => Listed {
                widest: index,
                signed,
                characters,
                row: SharedRow(Rc::new(row)),
            },
        };
        self.rows.push(listed);
    }
}

/// How many bytes `was` and `now` start with alike.
fn shared_start(was: &str, now: &str) -> usize {
    const STRIDE: usize = 4096;
    let (was, now) = (was.as_bytes(), now.as_bytes());
    let (was_strides, now_strides) = (was.as_chunks::<STRIDE>().0, now.as_chunks::<STRIDE>().0);
    let alike = was_strides
        .iter()
        .zip(now_strides)
        .take_while(|(was, now)| was == now)
        .count()
        * STRIDE;
    let rest = was[alike..].iter().zip(&now[alike..]);
    alike + rest.take_while(|(was, now)| was == now).count()
}

/// The least of what `place` gives the items `was` and `now` do not start with alike, `None` where they are the same.
fn first_changed<T: PartialEq, P: Ord>(was: &[T], now: &[T], place: impl Fn(&T) -> P) -> Option<P> {
    let alike = was
        .iter()
        .zip(now)
        .take_while(|(was, now)| was == now)
        .count();
    was[alike..].iter().chain(&now[alike..]).map(place).min()
}

/// The rows of one line: the line as it is drawn, `covering` the runs on it, then the message of each of its `notes`.
fn line_rows<'a>(
    written: &str,
    covering: impl Iterator<Item = (Range<usize>, TokenKind)>,
    notes: &[&'a CodeNote],
    number: u32,
    line: Option<LineMark>,
) -> Vec<Row> {
    let drawn = Drawn::of(written);
    let tokens = covering
        .map(|(range, kind)| (drawn.at(range.start)..drawn.at(range.end), kind))
        .collect();
    let mut on_line: Vec<(Range<usize>, &'a CodeNote)> = notes
        .iter()
        .map(|note| (drawn.columns(written, &note.columns), *note))
        .collect();
    on_line.sort_by_key(|(range, _)| range.start);
    let mut text = drawn.text;
    let marked = on_line
        .iter()
        .map(|(range, note)| {
            let range = match range.is_empty() {
                true => range.start..next_char(&text, range.start),
                false => range.clone(),
            };
            if range.end > text.len() {
                text.push(' ');
            }
            (range, note.tone)
        })
        .collect();
    let messages: Vec<Row> = on_line
        .iter()
        .filter_map(|(range, note)| {
            let message = note.message.as_ref()?;
            let indent = text[..range.start.min(text.len())].chars().count();
            Some(Row {
                line,
                text: format!("{}{message}", " ".repeat(indent)),
                message: Some(note.tone),
                ..Row::default()
            })
        })
        .collect();
    let code = Row {
        number: Some(number),
        line,
        text,
        tokens,
        marked,
        message: None,
    };
    std::iter::once(code).chain(messages).collect()
}

/// What a block's rows come to, read apart from any of them.
#[derive(Clone, Debug, PartialEq)]
struct Extent {
    /// Counts each time the rows followed what the block is handed.
    followed: u64,
    rows: usize,
    last_number: u32,
    signed: bool,
    widest: SharedRow,
}

/// A [`Listing`] that follows what its block reads, each row read on its own.
#[derive(Clone)]
pub(crate) struct Lines {
    listing: Rc<RefCell<Listing>>,
    extent: Memo<Extent>,
}

impl Lines {
    /// The rows of what `written` reads, numbered from `first_line`.
    pub(crate) fn following(first_line: u32, written: impl Fn() -> Written + 'static) -> Self {
        let listing = Rc::new(RefCell::new(Listing::new(first_line)));
        let followed = std::cell::Cell::new(0);
        let extent = {
            let listing = Rc::clone(&listing);
            memo(move || {
                let written = written();
                let mut listing = listing.borrow_mut();
                listing.follow(written);
                followed.set(followed.get() + 1);
                Extent {
                    followed: followed.get(),
                    rows: listing.len(),
                    last_number: listing.last_number(),
                    signed: listing.is_signed(),
                    widest: listing.widest().cloned().unwrap_or_default(),
                }
            })
        };
        Self { listing, extent }
    }

    fn read<T: Clone + PartialEq + 'static>(
        &self,
        read: impl Fn(&Extent) -> T + 'static,
    ) -> Memo<T> {
        let extent = self.extent;
        memo(move || extent.with(&read))
    }

    pub(crate) fn count(&self) -> Memo<usize> {
        self.read(|extent| extent.rows)
    }

    pub(crate) fn last_number(&self) -> Memo<u32> {
        self.read(|extent| extent.last_number)
    }

    /// Whether any row carries a sign.
    pub(crate) fn signed(&self) -> Memo<bool> {
        self.read(|extent| extent.signed)
    }

    /// The row of the most characters.
    pub(crate) fn widest(&self) -> Memo<SharedRow> {
        self.read(|extent| extent.widest.clone())
    }

    /// The row at `index`, whoever reads it woken only when that row changes.
    pub(crate) fn row(&self, index: usize) -> Memo<SharedRow> {
        let listing = Rc::clone(&self.listing);
        self.read(move |_| listing.borrow().row(index).cloned().unwrap_or_default())
    }
}

/// Where the row at `index` stands among `count`, as a reader counts them, from one: said of each since only the rows on screen are built.
pub(crate) fn place(index: usize, count: usize) -> SetPosition {
    let counted =
        |n: usize| NonZeroU32::new(u32::try_from(n).unwrap_or(u32::MAX)).unwrap_or(NonZeroU32::MAX);
    SetPosition {
        level: NonZeroU32::MIN,
        position: counted(index + 1),
        size: counted(count),
    }
}

/// The byte after the character at `at` in `text`, or one past its end, where a mark at the end of a line underlines a space set there for it.
fn next_char(text: &str, at: usize) -> usize {
    text[at.min(text.len())..]
        .chars()
        .next()
        .map_or(at + 1, |c| at + c.len_utf8())
}

/// A line as it is drawn, tabs set out to the next stop, and where each of its bytes as written went.
struct Drawn {
    text: String,
    moved: Vec<usize>,
}

impl Drawn {
    fn of(written: &str) -> Self {
        let mut text = String::with_capacity(written.len());
        let mut moved = vec![0usize; written.len() + 1];
        let mut column = 0;
        for (at, c) in written.char_indices() {
            moved[at..at + c.len_utf8()].fill(text.len());
            match c {
                '\t' => {
                    let width = TAB_WIDTH - column % TAB_WIDTH;
                    text.push_str(&" ".repeat(width));
                    column += width;
                }
                c => {
                    text.push(c);
                    column += 1;
                }
            }
        }
        moved[written.len()] = text.len();
        Self { text, moved }
    }

    fn at(&self, written: usize) -> usize {
        self.moved[written.min(self.moved.len() - 1)]
    }

    /// The bytes of the drawn line that 1-based character `columns` of `written` cover, both ends held to the line.
    fn columns(&self, written: &str, columns: &Range<u32>) -> Range<usize> {
        let byte_of = |column: u32| {
            written
                .char_indices()
                .nth(column.saturating_sub(1) as usize)
                .map_or(written.len(), |(at, _)| at)
        };
        let start = byte_of(columns.start);
        let end = byte_of(columns.end).max(start);
        self.at(start)..self.at(end)
    }
}

/// What a code row drawn on `ground` declares for its runs: each token in its style, its color taken toward the ink just far enough to read on `ground` (at 7:1 where the person asked for more contrast), and each stretch a mark covers underlined wavy in its tone over that, cut where either changes so no two runs overlap.
pub(crate) fn row_spans(row: &Row, styler: &TokenStyler, ground: Color) -> Vec<Span> {
    let owed = shared::text_contrast();
    let legible = |declared: Declared| match declared.color {
        Some(Paint::Solid(color)) => {
            declared.with_color(shared::readable_at(color.over(ground), ground, owed))
        }
        _ => declared,
    };
    let mut cuts: Vec<usize> = row
        .tokens
        .iter()
        .map(|(range, _)| range.clone())
        .chain(row.marked.iter().map(|(range, _)| range.clone()))
        .flat_map(|range| [range.start, range.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let ink = use_theme_tokens().ink();
    cuts.windows(2)
        .filter_map(|cut| {
            let (from, to) = (cut[0], cut[1]);
            let token = row
                .tokens
                .iter()
                .find(|(range, _)| range.start <= from && to <= range.end)
                .map(|(_, kind)| *kind)
                .filter(|kind| *kind != TokenKind::Plain);
            let mark = row
                .marked
                .iter()
                .find(|(range, _)| range.start <= from && to <= range.end)
                .map(|(_, tone)| *tone);
            if token.is_none() && mark.is_none() {
                return None;
            }
            let declared = token.map_or_else(Declared::default, |kind| legible(styler(kind)));
            let declared = match mark {
                Some(tone) => declared
                    .with_underline(true)
                    .with_decoration_style(DecorationStyle::Wavy)
                    .with_decoration_color(tone.color(ink)),
                None => declared,
            };
            Some(Span::new(from as u32..to as u32, declared))
        })
        .collect()
}

/// The wash a marked line is drawn on.
pub(crate) fn line_wash(mark: LineMark) -> Color {
    Wash::Held.tint(mark.tone().color(use_theme_tokens().ink()))
}

/// What a row is seen on: the block's `ground` over the theme's surface, under its line's wash if it is set apart. A theme's quiet surface may be a translucent wash, and an ink worked out against that alone reads against nothing.
pub(crate) fn row_ground(line: Option<LineMark>, ground: Color) -> Color {
    let ground = ground.over(shared::surface());
    line.map_or(ground, |mark| line_wash(mark).over(ground))
}

/// `tone` as an ink that reads on `background` at 4.5:1.
pub(crate) fn tone_ink(tone: Tone, background: Color) -> Color {
    shared::readable_on(tone.color(use_theme_tokens().ink()), background)
}

#[cfg(test)]
#[path = "listing.model.test.rs"]
mod model_tests;
