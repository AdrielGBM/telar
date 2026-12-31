//! What a [`code_view`](crate::code_view) draws, row by row: each line of the code as it is drawn, the runs its caller marked, its language colors or its escapes style, and the messages its marks carry on rows of their own.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::num::NonZeroU32;
use std::ops::{Deref, Range};
use std::rc::Rc;

use telar::focus::SetPosition;
use telar::motion::Tickable;
use telar::{
    Color, Declared, DecorationStyle, FontStyle, Handler, Memo, Paint, RwSignal, Span, Tone, memo,
    signal, untrack, use_theme_tokens,
};

use crate::display::code_view::code_view::CodeViewTokens;
use crate::display::code_view::coloring::{Coloring, Share};
use crate::display::code_view::language::CodeLanguage;
use crate::shared::{self, Wash};

const TAB_WIDTH: usize = 4;

/// What a run of source is, as far as its color goes: what a [`CodeLanguage`](crate::CodeLanguage) says of it, or what a caller marked it as.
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
    /// Brackets, commas and the like, which set the rest apart.
    Punctuation,
    /// An operator: `+`, `==`, `=>`.
    Operator,
    /// An attribute or annotation: a markup attribute's key, a Rust `#[…]`.
    Attribute,
    /// The tag a markup element opens with.
    Tag,
    /// A read of reactive state, such as a `.rsx` `$count`.
    Reactive,
    /// A style class, such as a `.rsx` `@card`.
    Class,
    /// The header that opens a section of a file, such as a `.rsx` `[view]`, or a heading in prose.
    Section,
    /// The name of a field, or a key of an object, a table or a style.
    Property,
    /// A variable or a parameter, where a language tells one by itself, such as a shell's `$HOME`.
    Variable,
    /// A constant, `true` and `null` among them.
    Constant,
    /// What stands for another character inside a string: `\n`, `\u{41}`, `%s`.
    Escape,
    /// What a change added, in a difference between two texts.
    Inserted,
    /// What a change removed, in a difference between two texts.
    Deleted,
    /// Emphasized prose, drawn slanted.
    Emphasis,
    /// Strong prose, drawn heavier.
    Strong,
    /// An address, or the words that lead to one.
    Link,
    /// What the language does not allow where it stands, underlined as well as colored.
    Invalid,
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

    /// A run over each of the `handles` baked with a `.rsx` source, colored as a read of the state it names is.
    pub fn handles(handles: &[Range<usize>]) -> Vec<Self> {
        let handles = handles.iter().cloned();
        handles
            .map(|range| Self::new(range, TokenKind::Reactive))
            .collect()
    }
}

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
        TokenKind::Operator => tokens.operator(),
        TokenKind::Property => tokens.property(),
        TokenKind::Variable => tokens.variable(),
        TokenKind::Constant => tokens.constant(),
        TokenKind::Escape => tokens.escape(),
        TokenKind::Inserted => tokens.inserted(),
        TokenKind::Deleted => tokens.deleted(),
        TokenKind::Emphasis => tokens.emphasis(),
        TokenKind::Strong => tokens.strong(),
        TokenKind::Link => tokens.link(),
        TokenKind::Invalid => tokens.invalid(),
    };
    let declared = Declared::default().with_color(color);
    match kind {
        TokenKind::Keyword | TokenKind::Function | TokenKind::Section | TokenKind::Strong => {
            declared.with_font_weight(shared::strong_weight())
        }
        TokenKind::Comment | TokenKind::Emphasis => declared.with_font_style(FontStyle::Italic),
        TokenKind::Link => declared.with_underline(true),
        TokenKind::Invalid => declared
            .with_underline(true)
            .with_decoration_style(DecorationStyle::Wavy),
        _ => declared,
    }
}

/// The color a kind of token is drawn in when the theme names none, for the mode in force: every one reads at 4.5:1 on the block's quiet ground in its mode, before a row takes it toward the ink its own ground needs.
pub(crate) fn default_token_color(kind: TokenKind) -> Color {
    let (light, dark) = match kind {
        TokenKind::Plain
        | TokenKind::Function
        | TokenKind::Variable
        | TokenKind::Emphasis
        | TokenKind::Strong => return use_theme_tokens().ink(),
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
        TokenKind::Operator => ([0.38, 0.30, 0.50], [0.76, 0.71, 0.86]),
        TokenKind::Property => ([0.15, 0.35, 0.60], [0.60, 0.78, 0.95]),
        TokenKind::Constant => ([0.65, 0.25, 0.20], [1.0, 0.65, 0.55]),
        TokenKind::Escape => ([0.0, 0.42, 0.40], [0.50, 0.90, 0.80]),
        TokenKind::Inserted => ([0.05, 0.42, 0.15], [0.50, 0.88, 0.55]),
        TokenKind::Deleted | TokenKind::Invalid => ([0.72, 0.10, 0.12], [1.0, 0.58, 0.55]),
        TokenKind::Link => ([0.05, 0.35, 0.75], [0.50, 0.75, 1.0]),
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
    pub tokens: Vec<LineRun<TokenKind>>,
    /// Runs of `text` an output's escapes style, which any of `tokens` is drawn over.
    pub styles: Vec<LineRun<SharedLook>>,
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

/// A code that is not drawn as it is written: a terminal's output, whose escapes say what it draws.
pub(crate) trait Output {
    /// Takes in the code as it is now, and answers the byte of [`text`](Self::text) the first line that may be drawn otherwise starts at.
    fn follow(&mut self, written: &str) -> Option<usize>;

    /// The lines as they are drawn.
    fn text(&self) -> &str;

    /// The runs of [`text`](Self::text) from byte `from` on that are drawn in a look of their own, in order and none over another.
    fn looks(&self, from: usize) -> Vec<(&Range<usize>, SharedLook)>;
}

/// How an [`Output`] says a run of its text is drawn.
pub(crate) trait Look {
    /// The run over `range` of a row seen on `ground`.
    fn span(&self, range: Range<u32>, ground: Color) -> Span;
}

/// A look the runs drawn alike share, equal to another when it is the same one.
#[derive(Clone)]
pub(crate) struct SharedLook(pub(crate) Rc<dyn Look>);

impl PartialEq for SharedLook {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for SharedLook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SharedLook(..)")
    }
}

/// What draws the text of a block out of its code.
pub(crate) enum Reader {
    /// The code is drawn as it is written.
    Plain,
    /// The code is drawn as it is written, with its tokens colored.
    Grammar(Box<dyn Coloring>),
    /// What is drawn is what the code leaves.
    Output(Box<dyn Output>),
}

/// What a block is handed to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Written {
    pub code: String,
    /// The runs its caller marked, which color their text over what its language says of it.
    pub spans: Vec<CodeSpan>,
    pub notes: Vec<CodeNote>,
    pub line_marks: Vec<(u32, LineMark)>,
}

impl Written {
    fn holds(&self, span: &CodeSpan) -> bool {
        span.range.start < span.range.end
            && span.range.end <= self.code.len()
            && self.code.is_char_boundary(span.range.start)
            && self.code.is_char_boundary(span.range.end)
    }
}

/// The rows a block draws, numbered from its first line: one per line of the code, a closing newline dropped and a carriage return before a newline left out, followed by a row for each message a note on it carries, in the order of their columns.
///
/// Told again what the block is handed, it keeps the rows of every line above the first that differs, so code that grows costs what was added to it. Its language reads a share of what changed then, and the rest as it is told to [color on](Self::color_on).
pub(crate) struct Listing {
    first_line: u32,
    written: Written,
    reader: Reader,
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
    pub(crate) fn new(first_line: u32, language: &CodeLanguage) -> Self {
        Self {
            first_line,
            written: Written::default(),
            reader: language.reader(),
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

    /// The line drawn on the row at `index` as it is written, or `None` for a message's row.
    pub(crate) fn line(&self, index: usize) -> Option<&str> {
        let number = self.row(index)?.number?;
        let line = (number - self.first_line) as usize;
        Some(line_at(&self.written.code, &self.starts, line))
    }

    /// Every line as it is written, one after another.
    pub(crate) fn written(&self) -> String {
        let lines = 0..self.first_rows.len();
        let lines: Vec<&str> = lines
            .map(|line| line_at(&self.written.code, &self.starts, line))
            .collect();
        lines.join("\n")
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

    /// Whether its language read all of the code.
    pub(crate) fn is_colored(&self) -> bool {
        match &self.reader {
            Reader::Grammar(coloring) => coloring.is_finished(),
            Reader::Plain | Reader::Output(_) => true,
        }
    }

    /// Lets its language read on, and answers whether that changed how a row is drawn.
    pub(crate) fn color_on(&mut self, share: Share) -> bool {
        let Some(bytes) = self.read_on(share) else {
            return false;
        };
        let lines = self.line_at_byte(bytes.start)..self.line_at_byte(bytes.end - 1) + 1;
        let from = self.starts[lines.start];
        let recolored: Vec<(usize, Row)> =
            Covering::of(self.tokens(from), &self.written.code, &self.starts)
                .over(lines.start.min(self.first_rows.len())..lines.end.min(self.first_rows.len()))
                .filter_map(|(line, runs)| {
                    let at = self.first_rows[line];
                    let row = &*self.rows[at].row;
                    let drawn = Drawn::of(line_at(&self.written.code, &self.starts, line));
                    let tokens = drawn.runs(runs);
                    (tokens != row.tokens).then(|| {
                        (
                            at,
                            Row {
                                tokens,
                                ..row.clone()
                            },
                        )
                    })
                })
                .collect();
        let changed = !recolored.is_empty();
        for (at, row) in recolored {
            self.rows[at].row = SharedRow(Rc::new(row));
        }
        changed
    }

    fn read_on(&mut self, share: Share) -> Option<Range<usize>> {
        match &mut self.reader {
            Reader::Grammar(coloring) => coloring.read_on(&self.written.code, &self.starts, share),
            Reader::Plain | Reader::Output(_) => None,
        }
    }

    /// The runs that color the code from byte `from` on, in the order they win in: those that lie in the code and start and end between its characters.
    fn tokens(&self, from: usize) -> Vec<(&Range<usize>, TokenKind)> {
        let tokens = match &self.reader {
            Reader::Grammar(coloring) => {
                let spans = coloring.spans();
                &spans[spans.partition_point(|span| span.range.end <= from)..]
            }
            Reader::Plain | Reader::Output(_) => &[],
        };
        self.written
            .spans
            .iter()
            .chain(tokens)
            .filter(|run| run.range.end > from && self.written.holds(run))
            .map(|run| (&run.range, run.kind))
            .collect()
    }

    /// The runs of the code from byte `from` on that an output styles.
    fn styles(&self, from: usize) -> Vec<(&Range<usize>, SharedLook)> {
        match &self.reader {
            Reader::Output(output) => output.looks(from),
            Reader::Plain | Reader::Grammar(_) => Vec::new(),
        }
    }

    /// The line the byte `at` is on.
    fn line_at_byte(&self, at: usize) -> usize {
        self.starts.partition_point(|&start| start <= at) - 1
    }

    /// Brings the rows in line with `now`, building again those from the first line it changes on, and lets its language read a share of the code where that changed and it is told to.
    pub(crate) fn follow(&mut self, mut now: Written, reads: bool) {
        let mut restyled = None;
        if let Reader::Output(output) = &mut self.reader {
            restyled = output.follow(&now.code);
            now.code = output.text().to_owned();
        }
        let same = shared_start(&self.written.code, &now.code);
        let recoded = self.written.code.len() != same || now.code.len() != same;
        let line = match self.rows.is_empty() {
            true => 0,
            false => match self.first_line_changed(&now, same, restyled) {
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
        if recoded && let Reader::Grammar(coloring) = &mut self.reader {
            coloring.changed(same, &self.starts);
        }
        let recolored = match reads && recoded {
            true => self.read_on(Share::Frame),
            false => None,
        };
        let line = recolored.map_or(line, |bytes| line.min(self.line_at_byte(bytes.start)));
        let kept = self
            .first_rows
            .get(line)
            .copied()
            .unwrap_or(self.rows.len());
        self.rows.truncate(kept);
        self.first_rows.truncate(line);
        self.build_from(self.first_rows.len());
    }

    /// The first line, counted from none, that `now` draws otherwise than what is listed, its code the same up to the byte `same` and its styles up to `restyled`.
    fn first_line_changed(
        &self,
        now: &Written,
        same: usize,
        restyled: Option<usize>,
    ) -> Option<usize> {
        let was = &self.written;
        let recoded = (was.code.len() != same || now.code.len() != same).then_some(same);
        let start = |span: &CodeSpan| span.range.start;
        // A run past the end of the code is left out until the code reaches it.
        let revalued = recoded.and_then(|same| {
            now.spans
                .iter()
                .filter(|span| span.range.end > same && was.holds(span) != now.holds(span))
                .map(start)
                .min()
        });
        let byte = [
            recoded,
            restyled,
            revalued,
            first_changed(&was.spans, &now.spans, start),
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
        let written = &self.written;
        let lines = match written.code.ends_with('\n') {
            true => self.starts.len() - 1,
            false => self.starts.len(),
        };
        let from = self.starts.get(line).copied().unwrap_or(written.code.len());
        let marks: HashMap<u32, LineMark> = written.line_marks.iter().copied().collect();
        let mut notes: HashMap<u32, Vec<&CodeNote>> = HashMap::new();
        for note in &written.notes {
            notes.entry(note.line).or_default().push(note);
        }
        let tokens = Covering::of(self.tokens(from), &written.code, &self.starts);
        let styles = Covering::of(self.styles(from), &written.code, &self.starts);
        let built: Vec<Vec<Row>> = tokens
            .over(line..lines)
            .zip(styles.over(line..lines))
            .map(|((line, tokens), (_, styles))| {
                let number = self.first_line + line as u32;
                line_rows(
                    line_at(&written.code, &self.starts, line),
                    tokens,
                    styles,
                    notes.get(&number).map_or(&[], Vec::as_slice),
                    number,
                    marks.get(&number).copied(),
                )
            })
            .collect();
        for rows in built {
            self.first_rows.push(self.rows.len());
            rows.into_iter().for_each(|row| self.push(row));
        }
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

/// The bytes of a line a run covers, and what is said of them.
pub(crate) type LineRun<Said> = (Range<usize>, Said);

/// The runs of a code, told line by line.
struct Covering<'a, Said> {
    /// In the order they win in, so where two cover the same text the earlier one colors it.
    runs: Vec<(&'a Range<usize>, Said)>,
    code: &'a str,
    starts: &'a [usize],
}

impl<'a, Said: Clone> Covering<'a, Said> {
    fn of(runs: Vec<(&'a Range<usize>, Said)>, code: &'a str, starts: &'a [usize]) -> Self {
        Self { runs, code, starts }
    }

    /// Each of `lines` with the runs on it, by their bytes in the line.
    fn over(self, lines: Range<usize>) -> impl Iterator<Item = (usize, Vec<LineRun<Said>>)> {
        let Self { runs, code, starts } = self;
        let mut by_start: Vec<usize> = (0..runs.len()).collect();
        by_start.sort_by_key(|&at| runs[at].0.start);
        let mut unopened = by_start.into_iter().peekable();
        let mut open: Vec<usize> = Vec::new();
        lines.map(move |line| {
            let start = starts[line];
            let end = start + line_at(code, starts, line).len();
            while let Some(at) = unopened.next_if(|&at| runs[at].0.start < end) {
                open.push(at);
            }
            open.retain(|&at| runs[at].0.end > start);
            open.sort_unstable();
            let covering = open.iter().map(|&at| &runs[at]).filter_map(|(run, said)| {
                let covered = run.start.max(start)..run.end.min(end);
                (covered.start < covered.end)
                    .then(|| (covered.start - start..covered.end - start, said.clone()))
            });
            (line, covering.collect())
        })
    }
}

/// The line at `index` of `code`, whose lines start at `starts`, without its end.
fn line_at<'a>(code: &'a str, starts: &[usize], index: usize) -> &'a str {
    let next = starts.get(index + 1).map(|next| next - 1);
    let line = &code[starts[index]..next.unwrap_or(code.len())];
    line.strip_suffix('\r').unwrap_or(line)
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
    tokens: Vec<LineRun<TokenKind>>,
    styles: Vec<LineRun<SharedLook>>,
    notes: &[&'a CodeNote],
    number: u32,
    line: Option<LineMark>,
) -> Vec<Row> {
    let drawn = Drawn::of(written);
    let (tokens, styles) = (drawn.runs(tokens), drawn.runs(styles));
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
        styles,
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

/// A listing whose language reads on a share each frame until it has read all of the code.
struct Painted {
    listing: RefCell<Listing>,
    /// Counts each time reading on changed a row.
    recolored: RwSignal<u64>,
    /// Whether this frame's share was read already, by a change to the code.
    has_read: Cell<bool>,
    ticker: u64,
}

impl Painted {
    fn follow(self: &Rc<Self>, written: Written) {
        let mut listing = self.listing.borrow_mut();
        let was_colored = listing.is_colored();
        let reads = was_colored || !self.has_read.get();
        listing.follow(written, reads);
        if !listing.is_colored() {
            self.has_read.set(true);
            let painted: Rc<dyn Tickable> = Rc::clone(self) as _;
            telar::motion::register(self.ticker, Rc::downgrade(&painted));
        }
    }
}

impl Tickable for Painted {
    fn tick(&self, _: web_time::Instant, scale: f32) {
        let share = match scale > 0.0 {
            true => Share::Frame,
            false => Share::Rest,
        };
        if self.has_read.replace(false) && share == Share::Frame {
            return;
        }
        if self.listing.borrow_mut().color_on(share) {
            self.recolored.update(|count| *count += 1);
        }
    }

    fn is_settled(&self) -> bool {
        self.listing.borrow().is_colored()
    }

    /// Coloring is no motion: a person who asked for less of it reads the same code, colored as gently.
    fn reducible(&self) -> bool {
        false
    }
}

/// A [`Listing`] that follows what its block reads, each row read on its own.
#[derive(Clone)]
pub(crate) struct Lines {
    painted: Rc<Painted>,
    extent: Memo<Extent>,
}

impl Lines {
    /// The rows of what `written` reads, in `language` and numbered from `first_line`.
    pub(crate) fn following(
        first_line: u32,
        language: &CodeLanguage,
        written: impl Fn() -> Written + 'static,
    ) -> Self {
        let painted = Rc::new(Painted {
            listing: RefCell::new(Listing::new(first_line, language)),
            recolored: signal(0),
            has_read: Cell::new(false),
            ticker: telar::motion::next_id(),
        });
        let followed = Cell::new(0);
        let extent = {
            let painted = Rc::clone(&painted);
            memo(move || {
                painted.follow(written());
                let listing = painted.listing.borrow();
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
        Self { painted, extent }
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

    /// The line drawn on the row at `index` as it is written, or `None` for a message's row, read without following it.
    pub(crate) fn line(&self, index: usize) -> Option<String> {
        untrack(|| {
            self.extent
                .with(|_| self.painted.listing.borrow().line(index).map(str::to_owned))
        })
    }

    /// Every line as it is written, one after another, read without following them.
    pub(crate) fn written(&self) -> String {
        untrack(|| {
            self.extent
                .with(|_| self.painted.listing.borrow().written())
        })
    }

    /// The row at `index`, whoever reads it woken only when that row changes.
    pub(crate) fn row(&self, index: usize) -> Memo<SharedRow> {
        let painted = Rc::clone(&self.painted);
        self.read(move |_| {
            painted.recolored.get();
            painted
                .listing
                .borrow()
                .row(index)
                .cloned()
                .unwrap_or_default()
        })
    }
}

/// Where the row at `index` stands among `count`, as a reader counts them, from one: said of each since only the rows on screen are built.
pub(crate) fn place(index: usize, count: usize) -> SetPosition {
    let counted =
        |n: usize| NonZeroU32::new(u32::try_from(n).unwrap_or(u32::MAX)).unwrap_or(NonZeroU32::MAX);
    SetPosition {
        level: NonZeroU32::MIN,
        position: counted(index + 1),
        size: Some(counted(count)),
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

    /// `runs` of the line as written, where the line as drawn has them.
    fn runs<Said>(&self, runs: Vec<LineRun<Said>>) -> Vec<LineRun<Said>> {
        runs.into_iter()
            .map(|(range, said)| (self.at(range.start)..self.at(range.end), said))
            .collect()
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

/// What a code row drawn on `ground` declares for its runs: each token in its style and each run an escape styles in what it says, its color taken toward the ink just far enough to read on `ground` (at 7:1 where the person asked for more contrast), and each stretch a mark covers underlined wavy in its tone over that, cut where either changes so no two runs overlap.
pub(crate) fn row_spans(
    row: &Row,
    styler: Handler<fn(TokenKind) -> Declared>,
    ground: Color,
) -> Vec<Span> {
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
        .chain(row.styles.iter().map(|(range, _)| range.clone()))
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
            let style = row
                .styles
                .iter()
                .find(|(range, _)| range.start <= from && to <= range.end)
                .map(|(_, look)| look);
            let range = from as u32..to as u32;
            let mut span = match (token, style) {
                (Some(kind), _) => Span::new(range, legible(styler.run(kind))),
                (None, Some(look)) => look.0.span(range, ground),
                (None, None) if mark.is_some() => Span::new(range, Declared::default()),
                (None, None) => return None,
            };
            if let Some(tone) = mark {
                span.over = span
                    .over
                    .with_underline(true)
                    .with_decoration_style(DecorationStyle::Wavy)
                    .with_decoration_color(tone.color(ink));
            }
            Some(span)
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
