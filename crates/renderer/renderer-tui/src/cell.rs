//! What one character cell holds.

use crate::color::Rgb;

/// A grapheme cluster stored inline. Long enough for every cluster a UI realistically renders — a four-person family emoji is 25 bytes and fits — so a cell never allocates and a buffer is one flat `Vec`. A longer cluster keeps its base character and drops the rest, which is what a terminal that cannot compose it would show anyway.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grapheme {
    buf: [u8; 27],
    len: u8,
}

impl Grapheme {
    /// A single space, which is also the default.
    pub const SPACE: Self = Self::from_ascii(b' ');

    const fn from_ascii(b: u8) -> Self {
        let mut buf = [0u8; 27];
        buf[0] = b;
        Self { buf, len: 1 }
    }

    /// Stores `s` as one cell's glyph: a terminal control character is replaced with U+FFFD, and a cluster too long to fit keeps only its first character.
    pub fn new(s: &str) -> Self {
        if s.chars().any(is_terminal_control) {
            return Self::from(REPLACEMENT);
        }
        let bytes = s.as_bytes();
        if bytes.len() <= 27 {
            let mut buf = [0u8; 27];
            buf[..bytes.len()].copy_from_slice(bytes);
            return Self {
                buf,
                len: bytes.len() as u8,
            };
        }
        match s.chars().next() {
            Some(c) => Self::from(c),
            None => Self::SPACE,
        }
    }

    /// The stored text.
    pub fn as_str(&self) -> &str {
        // The buffer only ever receives whole `str` slices or a whole encoded `char`.
        std::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or(" ")
    }
}

impl Default for Grapheme {
    fn default() -> Self {
        Self::SPACE
    }
}

impl From<char> for Grapheme {
    fn from(c: char) -> Self {
        let c = if is_terminal_control(c) {
            REPLACEMENT
        } else {
            c
        };
        let mut buf = [0u8; 27];
        let n = c.encode_utf8(&mut buf).len();
        Self { buf, len: n as u8 }
    }
}

const REPLACEMENT: char = '\u{FFFD}';

/// Whether `c` would drive the terminal instead of being shown: C0 controls, DEL and C1 controls. A raw ESC, BEL or CSI in cell text starts a sequence the terminal acts on.
pub(crate) fn is_terminal_control(c: char) -> bool {
    c.is_ascii_control() || ('\u{80}'..='\u{9f}').contains(&c)
}

/// The text attributes a terminal can carry that Telar's text style can ask for. Deliberately not the terminal's full SGR vocabulary: an attribute nothing upstream can express is one nothing can test.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Attrs(u8);

impl Attrs {
    /// Heavier weight.
    pub const BOLD: Self = Self(1 << 0);
    /// Slanted.
    pub const ITALIC: Self = Self(1 << 1);
    /// Reduced intensity.
    pub const DIM: Self = Self(1 << 2);
    /// The trailing column of a double-width grapheme. It draws nothing: the wide cell to its left already covers it, and writing anything here would push the row out of alignment.
    pub const WIDE_TAIL: Self = Self(1 << 3);
    /// A line under the glyph.
    pub const UNDERLINE: Self = Self(1 << 4);
    /// A line through the glyph.
    pub const STRIKETHROUGH: Self = Self(1 << 5);

    /// No attribute set.
    pub const NONE: Self = Self(0);

    /// Whether every attribute in `other` is set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// These attributes plus those in `other`.
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The attributes as a bit set, one bit per attribute.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Attributes from a bit set made by [`bits`](Self::bits).
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }
}

impl std::ops::BitOr for Attrs {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.with(rhs)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// One terminal cell: its grapheme, its colors and its attributes.
pub struct Cell {
    /// What the cell shows.
    pub glyph: Grapheme,
    /// The glyph's color.
    pub fg: Rgb,
    /// The cell's background color.
    pub bg: Rgb,
    /// The glyph's text attributes.
    pub attrs: Attrs,
    /// The link the glyph belongs to, as the [`CellBuffer`](crate::buffer::CellBuffer) it is in numbers them. `0` for none.
    pub link: u16,
}

impl Cell {
    /// A space on `bg`, with white foreground and no attributes or link.
    pub fn blank(bg: Rgb) -> Self {
        Self {
            glyph: Grapheme::SPACE,
            fg: Rgb::WHITE,
            bg,
            attrs: Attrs::NONE,
            link: 0,
        }
    }

    /// Whether this cell draws nothing but its background — so a writer can skip its foreground color entirely, which is most of a UI.
    pub fn is_blank(&self) -> bool {
        self.attrs.contains(Attrs::WIDE_TAIL) || self.glyph == Grapheme::SPACE
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank(Rgb::BLACK)
    }
}

#[cfg(test)]
#[path = "cell.test.rs"]
mod tests;
