//! A process's output as the terminal it was written for leaves it: the lines its escapes end up drawing, and the style of each run of them.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use anstyle_parse::{DefaultCharAccumulator, Params, Parser, Perform};
use telar::Destination;
use unicode_width::UnicodeWidthChar;

use crate::display::code_view::listing::{Output, Reader, SharedLook};

/// The language of what a program writes to a terminal.
pub(crate) struct Terminal;

impl Terminal {
    pub(crate) fn reader() -> Reader {
        Reader::Output(Box::new(Screen::default()))
    }
}

/// How far apart the columns a tab stops at are.
const TAB_STOP: usize = 8;
/// The farthest column an escape alone moves to, so a short output cannot ask for a line of any length.
const FARTHEST_COLUMN: usize = 500;

/// A color an output names: one of the terminal's sixteen, which the theme gives, or one given in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TerminalColor {
    /// The first eight, black, red, green, yellow, blue, magenta, cyan and white, and then the same ones bright.
    Named(u8),
    Full([u8; 3]),
}

impl TerminalColor {
    /// The color at `index` of a terminal's 256: the sixteen, a cube of six steps a channel, and a ramp of grays.
    fn indexed(index: u8) -> Self {
        match index {
            0..16 => Self::Named(index),
            16..232 => {
                let at = index - 16;
                let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
                Self::Full([level(at / 36), level(at / 6 % 6), level(at % 6)])
            }
            232.. => Self::Full([8 + 10 * (index - 232); 3]),
        }
    }
}

/// What an output's escapes say of a run of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TerminalStyle {
    pub ink: Option<TerminalColor>,
    pub ground: Option<TerminalColor>,
    pub bold: bool,
    pub faint: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// Its ink and its ground trade places.
    pub inverse: bool,
    pub link: Option<Rc<Destination>>,
}

/// A run of the text drawn, by byte range, and its style.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TerminalRun {
    pub range: Range<usize>,
    pub style: Rc<TerminalStyle>,
}

/// An output read up to the end of what it has written so far, going on from there as more of it comes.
#[derive(Default)]
pub(crate) struct Screen {
    written: String,
    parser: Parser<DefaultCharAccumulator>,
    page: Page,
}

impl Output for Screen {
    /// Reads what `written` adds to the output read before, or all of it where it is another.
    fn follow(&mut self, written: &str) -> Option<usize> {
        let read = match written.starts_with(&self.written) {
            true => self.written.len(),
            false => {
                *self = Self::default();
                0
            }
        };
        let more = &written[read..];
        self.written.push_str(more);
        for byte in more.bytes() {
            self.parser.advance(&mut self.page, byte);
        }
        self.page.draw()
    }

    fn text(&self) -> &str {
        &self.page.text
    }

    fn looks(&self, from: usize) -> Vec<(&Range<usize>, SharedLook)> {
        let runs = &self.page.runs;
        runs[runs.partition_point(|run| run.range.end <= from)..]
            .iter()
            .map(|run| (&run.range, SharedLook(Rc::clone(&run.style) as _)))
            .collect()
    }
}

/// What a cell holds: a character, or the second half of a wide one before it.
#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Character(char),
    Half,
}

/// One column of a line, its style by its place among the page's.
#[derive(Clone, Copy)]
struct Cell {
    glyph: Glyph,
    style: u32,
}

const BLANK: Cell = Cell {
    glyph: Glyph::Character(' '),
    style: 0,
};

#[derive(Default)]
struct Line {
    cells: Vec<Cell>,
    /// The characters that take no column of their own, by the column they are drawn on, in order.
    marks: Vec<(usize, char)>,
}

impl Line {
    /// Puts `glyph` of `width` columns at `column`, over whatever is there.
    fn put(&mut self, column: usize, glyph: char, width: usize, style: u32) {
        let end = column + width;
        self.widen(end);
        self.part(column);
        self.part(end);
        self.unmark(column..end);
        self.cells[column..end].fill(Cell {
            glyph: Glyph::Half,
            style,
        });
        self.cells[column].glyph = Glyph::Character(glyph);
    }

    fn mark(&mut self, column: usize, mark: char) {
        let whole = |at: &usize| self.cells.get(*at).is_some_and(|c| c.glyph != Glyph::Half);
        let Some(column) = (0..column).rev().find(whole) else {
            return;
        };
        let at = self.marks.partition_point(|(at, _)| *at <= column);
        self.marks.insert(at, (column, mark));
    }

    /// Blanks `columns`, those past the end of the line left as they are.
    fn blank(&mut self, columns: Range<usize>) {
        let end = columns.end.min(self.cells.len());
        let columns = columns.start.min(end)..end;
        self.part(columns.start);
        self.part(columns.end);
        self.unmark(columns.clone());
        self.cells[columns].fill(BLANK);
    }

    fn cut(&mut self, column: usize) {
        self.part(column);
        self.cells.truncate(column);
        self.unmark(column..usize::MAX);
    }

    fn widen(&mut self, columns: usize) {
        if self.cells.len() < columns {
            self.cells.resize(columns, BLANK);
        }
    }

    /// Blanks a wide character the start of `column` would cut in two.
    fn part(&mut self, column: usize) {
        if column > 0
            && self
                .cells
                .get(column)
                .is_some_and(|c| c.glyph == Glyph::Half)
        {
            self.cells[column - 1..=column].fill(BLANK);
            self.unmark(column - 1..column);
        }
    }

    fn unmark(&mut self, columns: Range<usize>) {
        let from = self.marks.partition_point(|(at, _)| *at < columns.start);
        let to = self.marks.partition_point(|(at, _)| *at < columns.end);
        self.marks.drain(from..to);
    }

    /// How many columns are drawn, blanks with no style at its end left out.
    fn drawn(&self) -> usize {
        let blank = |cell: &Cell| cell.glyph == BLANK.glyph && cell.style == 0;
        let last = self.cells.iter().rposition(|cell| !blank(cell));
        last.map_or(0, |last| last + 1)
    }
}

/// The lines an output has drawn, where its cursor is and what it writes in.
struct Page {
    lines: Vec<Line>,
    row: usize,
    column: usize,
    style: TerminalStyle,
    /// The place of `style` among `styles`, whose first is the style of plain text.
    pen: u32,
    styles: Vec<Rc<TerminalStyle>>,
    places: HashMap<TerminalStyle, u32>,
    /// Whether a program that takes the whole screen has it, which a terminal clears away with all it drew when the program ends.
    is_elsewhere: bool,
    /// The first line drawn otherwise than `text` has it.
    redrawn: Option<usize>,
    text: String,
    runs: Vec<TerminalRun>,
    /// Where each line starts in `text`.
    starts: Vec<usize>,
}

impl Default for Page {
    fn default() -> Self {
        let plain = TerminalStyle::default();
        Self {
            lines: vec![Line::default()],
            row: 0,
            column: 0,
            style: plain.clone(),
            pen: 0,
            places: HashMap::from([(plain.clone(), 0)]),
            styles: vec![Rc::new(plain)],
            is_elsewhere: false,
            redrawn: None,
            text: String::new(),
            runs: Vec::new(),
            starts: vec![0],
        }
    }
}

impl Page {
    /// Brings `text` and `runs` in line with the lines, and answers where the first line drawn again starts.
    fn draw(&mut self) -> Option<usize> {
        let first = self.redrawn.take()?;
        let start = match self.starts.get(first) {
            Some(start) => *start,
            None => self.text.len() + 1,
        };
        self.starts.truncate(first);
        self.text.truncate(start.saturating_sub(1));
        let runs = self.runs.partition_point(|run| run.range.start < start);
        self.runs.truncate(runs);
        for at in first..self.lines.len() {
            if at > 0 {
                self.text.push('\n');
            }
            self.starts.push(self.text.len());
            self.draw_line(at);
        }
        Some(start)
    }

    fn draw_line(&mut self, at: usize) {
        let line = &self.lines[at];
        let mut marks = line.marks.iter().peekable();
        let mut run = (self.text.len(), 0);
        for (column, cell) in line.cells[..line.drawn()].iter().enumerate() {
            if cell.style != run.1 {
                self.runs.extend(styled(&self.styles, run, self.text.len()));
                run = (self.text.len(), cell.style);
            }
            if let Glyph::Character(character) = cell.glyph {
                self.text.push(character);
            }
            while let Some((_, mark)) = marks.next_if(|(at, _)| *at == column) {
                self.text.push(*mark);
            }
        }
        self.runs.extend(styled(&self.styles, run, self.text.len()));
    }

    fn redraws(&mut self, line: usize) {
        self.redrawn = Some(self.redrawn.map_or(line, |first| first.min(line)));
    }

    fn line(&mut self) -> &mut Line {
        self.redraws(self.row);
        &mut self.lines[self.row]
    }

    fn next_line(&mut self) {
        self.row += 1;
        self.column = 0;
        if self.row == self.lines.len() {
            self.lines.push(Line::default());
            self.redraws(self.row);
        }
    }

    fn move_to_column(&mut self, column: usize) {
        let farthest = self.lines[self.row].cells.len().max(FARTHEST_COLUMN);
        self.column = column.min(farthest);
    }

    fn restyle(&mut self, amend: impl FnOnce(&mut TerminalStyle)) {
        amend(&mut self.style);
        self.pen = match self.places.get(&self.style) {
            Some(place) => *place,
            None => {
                let place = self.styles.len() as u32;
                self.styles.push(Rc::new(self.style.clone()));
                self.places.insert(self.style.clone(), place);
                place
            }
        };
    }
}

/// The run of the text from `run`'s start to `end` in its style, unless that is plain or the run is empty.
fn styled(styles: &[Rc<TerminalStyle>], run: (usize, u32), end: usize) -> Option<TerminalRun> {
    let (start, style) = run;
    (style != 0 && start < end).then(|| TerminalRun {
        range: start..end,
        style: Rc::clone(&styles[style as usize]),
    })
}

impl Perform for Page {
    fn print(&mut self, character: char) {
        let Some(width) = character.width().filter(|_| !self.is_elsewhere) else {
            return;
        };
        let (column, pen) = (self.column, self.pen);
        match width {
            0 => self.line().mark(column, character),
            _ => self.line().put(column, character, width, pen),
        }
        self.column += width;
    }

    fn execute(&mut self, byte: u8) {
        if self.is_elsewhere {
            return;
        }
        match byte {
            b'\n' => self.next_line(),
            b'\r' => self.column = 0,
            b'\t' => self.column = (self.column / TAB_STOP + 1) * TAB_STOP,
            0x08 => self.column = self.column.saturating_sub(1),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        if ignore {
            return;
        }
        let asked = params.iter().next().and_then(|param| param.first());
        let asked = asked.map_or(0, |param| usize::from(*param));
        let steps = asked.max(1);
        match (intermediates, action) {
            ([b'?'], b'h' | b'l') if matches!(asked, 47 | 1047 | 1049) => {
                self.is_elsewhere = action == b'h';
            }
            _ if self.is_elsewhere => {}
            ([], b'm') => self.restyle(|style| read_style(style, params)),
            ([], b'A') => self.row = self.row.saturating_sub(steps),
            ([], b'B') => self.row = (self.row + steps).min(self.lines.len() - 1),
            ([], b'C') => self.move_to_column(self.column + steps),
            ([], b'D') => self.column = self.column.saturating_sub(steps),
            ([], b'E') => {
                (self.row, self.column) = ((self.row + steps).min(self.lines.len() - 1), 0)
            }
            ([], b'F') => (self.row, self.column) = (self.row.saturating_sub(steps), 0),
            ([], b'G') => self.move_to_column(steps - 1),
            ([], b'K') => {
                let column = self.column;
                match asked {
                    0 => self.line().cut(column),
                    1 => self.line().blank(0..column + 1),
                    2 => self.line().cut(0),
                    _ => {}
                }
            }
            ([], b'J') if asked == 0 => {
                let column = self.column;
                self.line().cut(column);
                self.lines.truncate(self.row + 1);
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _: bool) {
        let [b"8", _, address @ ..] = params else {
            return;
        };
        // The address may hold the very `;` its escape is cut at.
        let address = address.join(&b';');
        let address = std::str::from_utf8(&address).ok();
        let link = address.and_then(|address| Destination::external(address).ok());
        self.restyle(|style| style.link = link.map(Rc::new));
    }
}

/// Amends `style` as the codes of a style escape say.
fn read_style(style: &mut TerminalStyle, params: &Params) {
    let mut codes = params.iter();
    while let Some(code) = codes.next() {
        match code[0] {
            0 => {
                *style = TerminalStyle {
                    link: style.link.take(),
                    ..TerminalStyle::default()
                }
            }
            1 => style.bold = true,
            2 => style.faint = true,
            3 => style.italic = true,
            4 => style.underline = code.get(1) != Some(&0),
            7 => style.inverse = true,
            9 => style.strikethrough = true,
            21 => style.underline = true,
            22 => (style.bold, style.faint) = (false, false),
            23 => style.italic = false,
            24 => style.underline = false,
            27 => style.inverse = false,
            29 => style.strikethrough = false,
            named @ 30..=37 => style.ink = Some(TerminalColor::Named(named as u8 - 30)),
            named @ 90..=97 => style.ink = Some(TerminalColor::Named(named as u8 - 82)),
            named @ 40..=47 => style.ground = Some(TerminalColor::Named(named as u8 - 40)),
            named @ 100..=107 => style.ground = Some(TerminalColor::Named(named as u8 - 92)),
            39 => style.ink = None,
            49 => style.ground = None,
            kind @ (38 | 48 | 58) => {
                let color = match code {
                    [_] => following_color(&mut codes),
                    [_, 5, index] => indexed(*index),
                    [_, 2, r, g, b] | [_, 2, _, r, g, b, ..] => full([*r, *g, *b]),
                    _ => None,
                };
                match (color, kind) {
                    (Some(color), 38) => style.ink = Some(color),
                    (Some(color), 48) => style.ground = Some(color),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// The color the codes after a 38, 48 or 58 give, written apart from it.
fn following_color<'a>(codes: &mut impl Iterator<Item = &'a [u16]>) -> Option<TerminalColor> {
    let mut next = || codes.next().map(|code| code[0]);
    match next()? {
        5 => indexed(next()?),
        2 => full([next()?, next()?, next()?]),
        _ => None,
    }
}

fn indexed(index: u16) -> Option<TerminalColor> {
    u8::try_from(index).ok().map(TerminalColor::indexed)
}

fn full(channels: [u16; 3]) -> Option<TerminalColor> {
    let [r, g, b] = channels.map(u8::try_from);
    Some(TerminalColor::Full([r.ok()?, g.ok()?, b.ok()?]))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "terminal.test.rs"]
mod tests;
