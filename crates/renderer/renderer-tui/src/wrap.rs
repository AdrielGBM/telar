//! Line breaking in character cells.
//!
//! One implementation, used by both the measurer layout asks and the painter that finally writes the glyphs. Two would be two chances to disagree about how many lines a paragraph takes, and the disagreement only ever shows up as a clipped last line in somebody else's terminal.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// What marks a line the clamp cut short.
pub const ELLIPSIS: &str = "…";

#[derive(Clone, Copy, Debug)]
/// How text is wrapped: the column to break at, and the line clamp if there is one.
pub struct WrapConfig {
    /// The widest a line may be, in cells. `0` is treated as `1`: a column that cannot hold one cell can hold nothing, and returning no lines at all loses the text instead of clipping it.
    pub max_cols: u16,
    /// Whether a line breaks at `max_cols`; otherwise only hard breaks split the text.
    pub wrap: bool,
    /// The most lines kept, or `None` for no limit.
    pub max_lines: Option<u16>,
    /// Whether the last kept line ends in an ellipsis when text was cut.
    pub ellipsis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// One visual line: its text, and the columns it occupies.
pub struct WrappedLine {
    /// Byte range into the original string.
    pub range: Range<usize>,
    /// The line's width in cells.
    pub cols: u16,
    /// Whether an ellipsis is appended when this line is drawn, and its `range` cut to make room.
    pub ellipsized: bool,
}

/// The width of one grapheme cluster in cells. Zero-width clusters (combining marks alone) count as one so they cannot make a line of infinite length.
pub fn grapheme_cols(g: &str) -> u16 {
    g.width().max(1) as u16
}

/// How many terminal columns a string occupies, counting wide glyphs as two.
pub fn line_cols(s: &str) -> u16 {
    s.graphemes(true).map(grapheme_cols).sum()
}

/// Wraps `text` to `cfg`, appending the resulting lines to `out`.
pub fn wrap(text: &str, cfg: &WrapConfig, out: &mut Vec<WrappedLine>) {
    out.clear();
    let max_cols = cfg.max_cols.max(1);
    let mut hard_start = 0usize;
    for hard in text.split_inclusive('\n') {
        let trimmed = hard.strip_suffix('\n').unwrap_or(hard);
        let end = hard_start + trimmed.len();
        if cfg.wrap {
            wrap_one(text, hard_start..end, max_cols, out);
        } else {
            out.push(WrappedLine {
                range: hard_start..end,
                cols: line_cols(trimmed),
                ellipsized: false,
            });
        }
        hard_start += hard.len();
    }
    if out.is_empty() {
        out.push(WrappedLine {
            range: 0..0,
            cols: 0,
            ellipsized: false,
        });
    }
    clamp(text, cfg, max_cols, out);
}

/// Greedy word wrap over one hard-broken line. A word wider than the whole column breaks mid-word rather than overflowing, because the alternative is a line the terminal truncates without telling anyone.
fn wrap_one(text: &str, span: Range<usize>, max_cols: u16, out: &mut Vec<WrappedLine>) {
    let slice = &text[span.clone()];
    if slice.is_empty() {
        out.push(WrappedLine {
            range: span,
            cols: 0,
            ellipsized: false,
        });
        return;
    }

    let base = span.start;
    let mut line_start = base;
    let mut line_cols = 0u16;
    // The width is carried with the position because the line up to a space is what the break keeps.
    let mut last_space: Option<(usize, u16)> = None;

    for (offset, g) in slice.grapheme_indices(true) {
        let at = base + offset;
        let w = grapheme_cols(g);
        let is_space = g.chars().all(char::is_whitespace);

        if line_cols + w > max_cols && at > line_start {
            let (cut, cols) = match last_space {
                // Break at the last space; the space itself belongs to neither line.
                Some((space_at, cols)) if space_at > line_start => (space_at, cols),
                // No space to break at: the word is wider than the column, so cut it here.
                _ => (at, line_cols),
            };
            out.push(WrappedLine {
                range: line_start..cut,
                cols,
                ellipsized: false,
            });
            line_start = skip_spaces(text, cut, span.end);
            line_cols = measure_between(text, line_start, at);
            last_space = None;
        }

        if is_space {
            last_space = Some((at, line_cols));
        }
        line_cols += w;
    }

    out.push(WrappedLine {
        range: line_start..span.end,
        cols: line_cols,
        ellipsized: false,
    });
}

fn skip_spaces(text: &str, from: usize, end: usize) -> usize {
    let mut at = from;
    for (offset, g) in text[from..end].grapheme_indices(true) {
        if !g.chars().all(char::is_whitespace) {
            return from + offset;
        }
        at = from + offset + g.len();
    }
    at
}

fn measure_between(text: &str, from: usize, to: usize) -> u16 {
    if from >= to {
        return 0;
    }
    line_cols(&text[from..to])
}

/// Applies `max_lines`, cutting the last kept line to make room for an ellipsis when one was asked for, and, where lines never break, every kept line wider than the column as well.
fn clamp(text: &str, cfg: &WrapConfig, max_cols: u16, out: &mut Vec<WrappedLine>) {
    if let Some(max_lines) = cfg.max_lines.filter(|n| (out.len() as u16) > *n) {
        out.truncate(max_lines.max(1) as usize);
        if cfg.ellipsis {
            let last = out.last_mut().expect("truncate keeps at least one line");
            ellipsize(text, last, max_cols);
        }
    }
    if cfg.ellipsis && !cfg.wrap {
        for line in out
            .iter_mut()
            .filter(|line| line.cols > max_cols && !line.ellipsized)
        {
            ellipsize(text, line, max_cols);
        }
    }
}

/// Cuts `line` to end in an ellipsis within `max_cols`.
fn ellipsize(text: &str, line: &mut WrappedLine, max_cols: u16) {
    let budget = max_cols.saturating_sub(line_cols(ELLIPSIS));
    let (range, cols) = cut_to(text, line.range.clone(), budget);
    line.range = range;
    line.cols = cols + line_cols(ELLIPSIS);
    line.ellipsized = true;
}

/// The longest prefix of `range` that fits in `budget` cells, on a grapheme boundary.
fn cut_to(text: &str, range: Range<usize>, budget: u16) -> (Range<usize>, u16) {
    let mut cols = 0u16;
    let mut end = range.start;
    for (offset, g) in text[range.clone()].grapheme_indices(true) {
        let w = grapheme_cols(g);
        if cols + w > budget {
            break;
        }
        cols += w;
        end = range.start + offset + g.len();
    }
    (range.start..end, cols)
}

#[cfg(test)]
#[path = "wrap.test.rs"]
mod tests;
