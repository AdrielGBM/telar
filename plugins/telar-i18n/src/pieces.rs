use std::fmt;

use writeable::{Part, PartsWrite, Writeable};

use telar::i18n::Direction;

/// The pieces of a date or a time written in numbers, read off one written so: its parts, in order, and what stands between them, with the way the parts run.
pub(crate) struct Pieces<P> {
    pub(crate) pieces: Vec<P>,
    pub(crate) reads: Direction,
    between: String,
    in_part: bool,
    field: fn(Part) -> Option<P>,
    mark: fn(String) -> P,
}

impl<P> Pieces<P> {
    /// Reads `written`, `field` naming the piece each of its parts is and `mark` making one of what stands between two.
    pub(crate) fn read(
        written: &impl Writeable,
        field: fn(Part) -> Option<P>,
        mark: fn(String) -> P,
    ) -> Self {
        let mut pieces = Self {
            pieces: Vec::new(),
            reads: Direction::Ltr,
            between: String::new(),
            in_part: false,
            field,
            mark,
        };
        let _ = written.write_to_parts(&mut pieces);
        pieces.close_between();
        pieces
    }

    /// Ends what stands after the last part, and reads the marks between the parts: a formatter sets a right-to-left mark between them where the locale reads them from the right, the parts themselves being numbers that run left to right.
    fn close_between(&mut self) {
        let raw = std::mem::take(&mut self.between);
        if raw.chars().any(|c| matches!(c, '\u{200f}' | '\u{061c}')) {
            self.reads = Direction::Rtl;
        }
        let between: String = raw
            .chars()
            .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}'))
            .collect();
        if !between.is_empty() && !self.pieces.is_empty() {
            self.pieces.push((self.mark)(between));
        }
    }
}

impl<P> fmt::Write for Pieces<P> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if !self.in_part {
            self.between.push_str(text);
        }
        Ok(())
    }
}

impl<P> PartsWrite for Pieces<P> {
    type SubPartsWrite = Self;

    fn with_part(
        &mut self,
        part: Part,
        mut write: impl FnMut(&mut Self) -> fmt::Result,
    ) -> fmt::Result {
        match (self.field)(part) {
            Some(piece) if !self.in_part => {
                self.close_between();
                self.pieces.push(piece);
                self.in_part = true;
                let written = write(self);
                self.in_part = false;
                written
            }
            _ => write(self),
        }
    }
}
