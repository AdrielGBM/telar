//! What a [`code_view`](crate::code_view) draws, row by row: each line of the code as it is drawn, the runs its caller marked or its language colors, and the messages its marks carry on rows of their own.

use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;

use telar::focus::SetPosition;
use telar::highlight::{Highlight, SyntaxKind};
use telar::{Color, Declared, DecorationStyle, FontStyle, Paint, Span, Tone, use_theme_tokens};

use crate::shared;
use crate::workbench::code_view::code_view::CodeViewTokens;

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
pub struct CodeMark {
    /// The line it points at, numbered as the block numbers its lines.
    pub line: u32,
    /// The columns it covers, counted from 1, the end not included.
    pub columns: Range<u32>,
    /// The tone of its underline.
    pub tone: Tone,
    /// What is said about the stretch, drawn on a row of its own under the line. `None` draws only the underline.
    pub message: Option<String>,
}

impl CodeMark {
    /// A mark in the danger tone with no message.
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
    let [r, g, b] = if telar::is_dark() { dark } else { light };
    Color::rgba(r, g, b, 1.0)
}

/// One row of the block: a line of the code, or the message a mark on the line above carries.
#[derive(Clone, Debug, PartialEq)]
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
    /// Where the row stands among all the block's rows, which a reader is told since only the rows on screen are built.
    pub place: SetPosition,
}

/// The rows `code` is drawn as, numbered from `first_line`: one per line, a closing newline dropped and a carriage return before a newline left out, followed by a row for each message a mark on it carries, in the order of their columns.
pub(crate) fn rows(
    code: &str,
    spans: &[CodeSpan],
    marks: &[CodeMark],
    line_marks: &[(u32, LineMark)],
    first_line: u32,
) -> Vec<Row> {
    let kept = code.strip_suffix('\n').unwrap_or(code);
    let kept = kept.strip_suffix('\r').unwrap_or(kept);
    let spans: Vec<&CodeSpan> = spans
        .iter()
        .filter(|span| {
            span.range.start < span.range.end
                && span.range.end <= code.len()
                && code.is_char_boundary(span.range.start)
                && code.is_char_boundary(span.range.end)
        })
        .collect();
    let lines = kept.split('\n').count();
    let shown = first_line..first_line.saturating_add(lines as u32);
    let messages = marks
        .iter()
        .filter(|mark| mark.message.is_some() && shown.contains(&mark.line))
        .count();
    let place = placing(lines + messages);
    let mut rows = Vec::with_capacity(lines + messages);
    let mut by_start: Vec<usize> = (0..spans.len()).collect();
    by_start.sort_by_key(|&at| spans[at].range.start);
    let mut unopened = by_start.into_iter().peekable();
    let mut open: Vec<usize> = Vec::new();
    let mut start = 0;
    for (index, written) in kept.split('\n').enumerate() {
        let number = first_line + index as u32;
        let line = line_marks
            .iter()
            .rev()
            .find(|(at, _)| *at == number)
            .map(|(_, mark)| *mark);
        let written = written.strip_suffix('\r').unwrap_or(written);
        let drawn = Drawn::of(written);
        let end = start + written.len();
        while let Some(at) = unopened.next_if(|&at| spans[at].range.start < end) {
            open.push(at);
        }
        open.retain(|&at| spans[at].range.end > start);
        // The order the caller gave them in, so where two runs cover the same text the earlier one colors it.
        open.sort_unstable();
        let tokens = open
            .iter()
            .map(|&at| spans[at])
            .filter_map(|span| {
                let from = span.range.start.max(start);
                let to = span.range.end.min(start + written.len());
                (from < to).then(|| (drawn.at(from - start)..drawn.at(to - start), span.kind))
            })
            .collect();
        let mut text = drawn.text.clone();
        let mut on_line: Vec<(Range<usize>, &CodeMark)> = marks
            .iter()
            .filter(|mark| mark.line == number)
            .map(|mark| (drawn.columns(written, &mark.columns), mark))
            .collect();
        on_line.sort_by_key(|(range, _)| range.start);
        let marked = on_line
            .iter()
            .map(|(range, mark)| {
                let range = match range.is_empty() {
                    true => range.start..next_char(&text, range.start),
                    false => range.clone(),
                };
                if range.end > text.len() {
                    text.push(' ');
                }
                (range, mark.tone)
            })
            .collect();
        rows.push(Row {
            number: Some(number),
            line,
            text: text.clone(),
            tokens,
            marked,
            message: None,
            place: place(rows.len()),
        });
        for (range, mark) in &on_line {
            let Some(message) = &mark.message else {
                continue;
            };
            let indent = text[..range.start.min(text.len())].chars().count();
            rows.push(Row {
                number: None,
                line,
                text: format!("{}{message}", " ".repeat(indent)),
                tokens: Vec::new(),
                marked: Vec::new(),
                message: Some(mark.tone),
                place: place(rows.len()),
            });
        }
        start += written.len() + 1;
        if code[start - 1..].starts_with("\r\n") {
            start += 1;
        }
    }
    rows
}

/// Where the row at index `at` stands among `size` rows, as a reader counts them, from one.
fn placing(size: usize) -> impl Fn(usize) -> SetPosition {
    let count =
        |n: usize| NonZeroU32::new(u32::try_from(n).unwrap_or(u32::MAX)).unwrap_or(NonZeroU32::MAX);
    let size = count(size);
    move |at| SetPosition {
        level: NonZeroU32::MIN,
        position: count(at + 1),
        size,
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
    mark.tone()
        .color(use_theme_tokens().ink())
        .with_alpha(shared::held_wash().a)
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
