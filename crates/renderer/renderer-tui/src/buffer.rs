//! The cell grid, and turning one frame's difference from the last into terminal output.

use std::sync::Arc;

use unicode_width::UnicodeWidthStr;

use crate::cell::{Attrs, Cell, Grapheme, is_terminal_control};
use crate::color::{ColorDepth, Rgb, to_ansi16, to_ansi256};

/// The cell grid one frame is painted into, and diffed against the last.
pub struct CellBuffer {
    cols: u16,
    rows: u16,
    cells: Vec<Cell>,
    // The URIs this frame's cells link to; a cell's `link` is an index into it, plus one.
    links: Vec<Arc<str>>,
}

impl CellBuffer {
    /// A grid of `cols`×`rows` blank cells on `bg`.
    pub fn new(cols: u16, rows: u16, bg: Rgb) -> Self {
        Self {
            cols,
            rows,
            cells: vec![Cell::blank(bg); cols as usize * rows as usize],
            links: Vec::new(),
        }
    }

    /// The grid's width in cells.
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// The grid's height in cells.
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// Resizes to `cols`×`rows`, discarding the old contents. The caller repaints the frame anyway, and carrying pixels across a resize is what leaves a stale column down the edge of the screen.
    pub fn resize(&mut self, cols: u16, rows: u16, bg: Rgb) {
        self.cols = cols;
        self.rows = rows;
        self.links.clear();
        self.cells.clear();
        self.cells
            .resize(cols as usize * rows as usize, Cell::blank(bg));
    }

    /// Blanks every cell onto `bg` and forgets the frame's links, keeping the size.
    pub fn clear(&mut self, bg: Rgb) {
        let blank = Cell::blank(bg);
        self.cells.fill(blank);
        self.links.clear();
    }

    fn index(&self, col: u16, row: u16) -> Option<usize> {
        (col < self.cols && row < self.rows)
            .then(|| row as usize * self.cols as usize + col as usize)
    }

    /// The cell at `col`, `row`, or `None` outside the grid.
    pub fn get(&self, col: u16, row: u16) -> Option<&Cell> {
        self.index(col, row).map(|i| &self.cells[i])
    }

    /// The cell at `col`, `row` for writing, or `None` outside the grid.
    pub fn get_mut(&mut self, col: u16, row: u16) -> Option<&mut Cell> {
        self.index(col, row).map(|i| &mut self.cells[i])
    }

    /// Writes a grapheme at `col`, claiming the next column too when the terminal will render it two cells wide. Returns how many columns it took, so a caller laying out a run advances correctly.
    pub fn put(&mut self, col: u16, row: u16, glyph: Grapheme, fg: Rgb, attrs: Attrs) -> u16 {
        let width = glyph.as_str().width().max(1) as u16;
        let Some(i) = self.index(col, row) else {
            return width;
        };
        self.release(col, row);
        // A wide glyph with only one column left would spill into the next row; a space keeps the grid honest.
        if width == 2 && col + 1 >= self.cols {
            self.cells[i].glyph = Grapheme::SPACE;
            return width;
        }
        if width == 2 {
            self.release(col + 1, row);
        }
        self.cells[i].glyph = glyph;
        self.cells[i].fg = fg;
        self.cells[i].attrs = attrs;
        self.cells[i].link = 0;
        if width == 2 {
            let tail = i + 1;
            self.cells[tail].glyph = Grapheme::SPACE;
            self.cells[tail].fg = fg;
            self.cells[tail].attrs = attrs.with(Attrs::WIDE_TAIL);
            self.cells[tail].link = 0;
            self.cells[tail].bg = self.cells[i].bg;
        }
        width
    }

    /// The number cells linking to `uri` carry this frame. `0`, no link, once a frame holds more distinct links than a cell can number.
    pub fn link_id(&mut self, uri: &str) -> u16 {
        if let Some(index) = self.links.iter().position(|known| &**known == uri) {
            return index as u16 + 1;
        }
        let Ok(id) = u16::try_from(self.links.len() + 1) else {
            return 0;
        };
        self.links.push(uri.into());
        id
    }

    /// The URI a cell's `link` names.
    pub fn link_uri(&self, link: u16) -> Option<&str> {
        let index = usize::from(link).checked_sub(1)?;
        self.links.get(index).map(|uri| &**uri)
    }

    /// Whether the cell at `col` is the leading half of a double-width grapheme.
    fn is_wide_head(&self, col: u16, row: u16) -> bool {
        self.get(col + 1, row)
            .is_some_and(|c| c.attrs.contains(Attrs::WIDE_TAIL))
    }

    /// Blanks the other half of the double-width grapheme the cell at `col` belongs to, so overwriting one half never leaves the other behind.
    fn release(&mut self, col: u16, row: u16) {
        let Some(i) = self.index(col, row) else {
            return;
        };
        let partner = if self.cells[i].attrs.contains(Attrs::WIDE_TAIL) {
            col.checked_sub(1).and_then(|head| self.index(head, row))
        } else if self.is_wide_head(col, row) {
            Some(i + 1)
        } else {
            None
        };
        if let Some(partner) = partner {
            self.cells[partner].glyph = Grapheme::SPACE;
            self.cells[partner].attrs = Attrs::NONE;
        }
    }

    /// Appends the escape sequences that turn `previous` into `self`. An unchanged frame appends nothing.
    pub fn diff_into(&self, previous: &CellBuffer, depth: ColorDepth, out: &mut Vec<u8>) {
        let sized_alike = previous.cols == self.cols && previous.rows == self.rows;
        let mut pen = Pen::unset();
        let mut cursor: Option<(u16, u16)> = None;
        // The OSC 8 hyperlink the terminal is currently writing, which outlives cursor moves and attribute resets alike.
        let mut open_link: Option<&str> = None;

        for row in 0..self.rows {
            let mut col = 0;
            while col < self.cols {
                let i = row as usize * self.cols as usize + col as usize;
                let cell = &self.cells[i];
                if cell.attrs.contains(Attrs::WIDE_TAIL) {
                    col += 1;
                    continue;
                }
                let wide = self.is_wide_head(col, row);
                let span = if wide { 2 } else { 1 };
                let unchanged = sized_alike
                    && (0..span).all(|k| {
                        previous.get(col + k, row).is_some_and(|p| {
                            let c = &self.cells[i + k as usize];
                            p == c && previous.link_uri(p.link) == self.link_uri(c.link)
                        })
                    });
                if unchanged {
                    col += span;
                    continue;
                }
                if cursor != Some((col, row)) {
                    write_move(out, col, row);
                }
                pen.apply(cell, depth, out);
                let link = self.link_uri(cell.link);
                if link != open_link {
                    write_hyperlink(out, link);
                    open_link = link;
                }
                out.extend_from_slice(cell.glyph.as_str().as_bytes());
                cursor = Some((col + span, row));
                col += span;
            }
        }
        if open_link.is_some() {
            write_hyperlink(out, None);
        }
        if !out.is_empty() {
            out.extend_from_slice(b"\x1b[0m");
        }
    }
}

/// Opens an OSC 8 hyperlink to `uri`, or closes the open one. A terminal that does not know the sequence skips it and shows the text alone.
fn write_hyperlink(out: &mut Vec<u8>, uri: Option<&str>) {
    out.extend_from_slice(b"\x1b]8;;");
    if let Some(uri) = uri {
        // Control characters would end the sequence early and spill the rest of the URI onto the screen.
        let safe: String = uri.chars().filter(|&c| !is_terminal_control(c)).collect();
        out.extend_from_slice(safe.as_bytes());
    }
    out.extend_from_slice(b"\x1b\\");
}

fn write_move(out: &mut Vec<u8>, col: u16, row: u16) {
    out.extend_from_slice(b"\x1b[");
    write_u16(out, row + 1);
    out.push(b';');
    write_u16(out, col + 1);
    out.push(b'H');
}

fn write_u16(out: &mut Vec<u8>, mut v: u16) {
    let mut digits = [0u8; 5];
    let mut n = 0;
    loop {
        digits[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
        if v == 0 {
            break;
        }
    }
    for i in (0..n).rev() {
        out.push(digits[i]);
    }
}

/// The terminal's current graphic state, so a frame only says what changed.
struct Pen {
    fg: Option<Rgb>,
    bg: Option<Rgb>,
    attrs: Option<Attrs>,
}

impl Pen {
    fn unset() -> Self {
        Self {
            fg: None,
            bg: None,
            attrs: None,
        }
    }

    fn apply(&mut self, cell: &Cell, depth: ColorDepth, out: &mut Vec<u8>) {
        let attrs = Attrs::from_bits(cell.attrs.bits() & !Attrs::WIDE_TAIL.bits());
        // Turning an attribute *off* has no SGR of its own that is safe across terminals, so the whole pen is reset and restated. Turning one on is additive and costs one parameter.
        let clears = self
            .attrs
            .is_some_and(|current| current.bits() & !attrs.bits() != 0);
        if clears || self.attrs.is_none() {
            out.extend_from_slice(b"\x1b[0m");
            self.fg = None;
            self.bg = None;
            self.attrs = Some(Attrs::NONE);
        }
        let current = self.attrs.unwrap_or(Attrs::NONE);
        for (flag, code) in [
            (Attrs::BOLD, b"\x1b[1m".as_slice()),
            (Attrs::DIM, b"\x1b[2m".as_slice()),
            (Attrs::ITALIC, b"\x1b[3m".as_slice()),
            (Attrs::UNDERLINE, b"\x1b[4m".as_slice()),
            (Attrs::STRIKETHROUGH, b"\x1b[9m".as_slice()),
        ] {
            if attrs.contains(flag) && !current.contains(flag) {
                out.extend_from_slice(code);
            }
        }
        self.attrs = Some(attrs);

        if self.bg != Some(cell.bg) {
            write_color(out, cell.bg, false, depth);
            self.bg = Some(cell.bg);
        }
        // A blank cell paints only its background, so its foreground is not worth a sequence.
        if !cell.is_blank() && self.fg != Some(cell.fg) {
            write_color(out, cell.fg, true, depth);
            self.fg = Some(cell.fg);
        }
    }
}

fn write_color(out: &mut Vec<u8>, c: Rgb, foreground: bool, depth: ColorDepth) {
    match depth {
        ColorDepth::TrueColor => {
            out.extend_from_slice(if foreground {
                b"\x1b[38;2;"
            } else {
                b"\x1b[48;2;"
            });
            write_u16(out, c.r as u16);
            out.push(b';');
            write_u16(out, c.g as u16);
            out.push(b';');
            write_u16(out, c.b as u16);
            out.push(b'm');
        }
        ColorDepth::Ansi256 => {
            out.extend_from_slice(if foreground {
                b"\x1b[38;5;"
            } else {
                b"\x1b[48;5;"
            });
            write_u16(out, to_ansi256(c) as u16);
            out.push(b'm');
        }
        ColorDepth::Ansi16 => {
            let idx = to_ansi16(c);
            // 30-37 / 40-47 for the first eight, 90-97 / 100-107 for the bright half.
            let base = match (foreground, idx < 8) {
                (true, true) => 30,
                (true, false) => 82,
                (false, true) => 40,
                (false, false) => 92,
            };
            out.extend_from_slice(b"\x1b[");
            write_u16(out, base as u16 + idx as u16);
            out.push(b'm');
        }
    }
}

#[cfg(test)]
#[path = "buffer.test.rs"]
mod tests;

/// A model of what a terminal ends up showing, built by replaying the bytes [`CellBuffer::diff_into`] wrote.
///
/// The diff's whole contract is "apply this to the previous frame and you have the new one", and nothing short of interpreting the output actually checks it: comparing two buffers proves they differ, not that the escape sequences between them are right.
#[cfg(test)]
pub(crate) struct TerminalModel {
    cols: u16,
    rows: u16,
    glyphs: Vec<String>,
    cursor: (u16, u16),
}

#[cfg(test)]
impl TerminalModel {
    pub(crate) fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            glyphs: vec![" ".to_string(); cols as usize * rows as usize],
            cursor: (0, 0),
        }
    }

    pub(crate) fn apply(&mut self, bytes: &[u8]) {
        let text = std::str::from_utf8(bytes).expect("the writer only emits UTF-8");
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\x1b' {
                self.put(c);
                continue;
            }
            // Every escape this writer emits is a CSI or an OSC 8 hyperlink; only the CSIs that move the cursor change what ends up on the screen.
            let introducer = chars.next();
            if introducer == Some(']') {
                while let Some(c) = chars.next() {
                    if c == '\x1b' {
                        chars.next();
                        break;
                    }
                }
                continue;
            }
            if introducer == Some('[') {
                let mut params = String::new();
                let final_byte = loop {
                    match chars.next() {
                        Some(c) if c.is_ascii_alphabetic() => break c,
                        Some(c) => params.push(c),
                        None => return,
                    }
                };
                if final_byte == 'H' {
                    let mut parts = params.split(';');
                    let row: u16 = parts.next().unwrap_or("1").parse().unwrap_or(1);
                    let col: u16 = parts.next().unwrap_or("1").parse().unwrap_or(1);
                    self.cursor = (col.saturating_sub(1), row.saturating_sub(1));
                }
            }
        }
    }

    fn put(&mut self, c: char) {
        let (col, row) = self.cursor;
        let width = unicode_width::UnicodeWidthChar::width(c)
            .unwrap_or(1)
            .max(1) as u16;
        if col < self.cols && row < self.rows {
            self.glyphs[row as usize * self.cols as usize + col as usize] = c.to_string();
            // A double-width glyph covers the next column outright: whatever was there is gone, and the column contributes nothing of its own to the row.
            if width == 2 && col + 1 < self.cols {
                self.glyphs[row as usize * self.cols as usize + col as usize + 1] = String::new();
            }
        }
        self.cursor = (col + width, row);
    }

    /// The glyph in each column of one row. A column a wide glyph covers is empty, as it is on screen.
    pub(crate) fn row(&self, row: u16) -> Vec<String> {
        (0..self.cols)
            .map(|c| self.glyphs[row as usize * self.cols as usize + c as usize].clone())
            .collect()
    }
}

#[cfg(test)]
#[path = "buffer.replay.test.rs"]
mod replay_tests;
