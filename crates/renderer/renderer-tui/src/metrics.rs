//! What a string is worth to layout when a "pixel" is a fraction of a character cell.

use geometry_core::CellSize;
use renderer_core::{
    InlineBox, Span, TextAlign, TextLine, TextMetrics, TextPlacement, TextStyle, TextWrap,
    case_text,
};
use semantics_core::Direction;
use unicode_segmentation::UnicodeSegmentation;

use crate::wrap::{WrapConfig, WrappedLine, grapheme_cols, line_cols, wrap};

/// The paragraph as a terminal shows it: in the case its style shows it in, with each reading written after its base in parentheses, since a cell has no room above a letter to set one in (see [`renderer_core::CasedText::with_readings_inline`]), and each box set among its words as wide in columns as it is in cells of `cell` (see [`renderer_core::CasedText::with_boxes_widened`]). What every measure and the painter work from, so the cells laid out are the cells drawn.
pub(crate) fn shown<'a>(
    text: &'a str,
    spans: Option<&'a [Span]>,
    style: &TextStyle,
    cell: CellSize,
) -> renderer_core::CasedText<'a> {
    case_text(text, spans, style)
        .with_readings_inline()
        .with_boxes_widened(|held| usize::from(cells(held.width, cell.width()).max(1)))
}

/// How many cells `length` takes of cells `cell` long, a length a hair over a whole number of them counted as that number.
fn cells(length: f32, cell: f32) -> u16 {
    match cell > 0.0 {
        true => (length / cell - 1.0e-3)
            .ceil()
            .clamp(0.0, f32::from(u16::MAX)) as u16,
        false => 0,
    }
}

/// How many rows each of `lines` of `spans`' paragraph grows above the row its text is on, and below it, to hold the boxes standing on that row: a box reaches up from the row's bottom by its ascent, and down from there by its descent.
pub(crate) fn reach(
    spans: Option<&[Span]>,
    lines: &[WrappedLine],
    cell: CellSize,
) -> Vec<(u16, u16)> {
    lines
        .iter()
        .map(|line| {
            boxes_on(spans, line)
                .map(|(_, held)| {
                    (
                        cells(held.ascent(), cell.height()).saturating_sub(1),
                        cells(held.descent(), cell.height()),
                    )
                })
                .fold((0, 0), |(up, down), (a, d)| (up.max(a), down.max(d)))
        })
        .collect()
}

/// The boxes whose stand-ins begin on `line`, each with the byte its stand-ins begin at.
fn boxes_on<'s>(
    spans: Option<&'s [Span]>,
    line: &'s WrappedLine,
) -> impl Iterator<Item = (usize, InlineBox)> + 's {
    spans
        .unwrap_or(&[])
        .iter()
        .filter_map(|span| span.inline.map(|held| (span.range.start as usize, held)))
        .filter(|(at, _)| line.range.contains(at))
}

/// The row each line of a paragraph whose lines grow by `reach` sets its text on, counted from the paragraph's top row, and how many rows the paragraph takes in all.
pub(crate) fn text_rows(reach: &[(u16, u16)]) -> (Vec<u32>, u32) {
    let mut top = 0u32;
    let rows = reach
        .iter()
        .map(|&(up, down)| {
            let row = top + u32::from(up);
            top = row + 1 + u32::from(down);
            row
        })
        .collect();
    (rows, top)
}

/// The column a line `width` columns wide starts at in a box `cols` wide, as `style`'s alignment places it in its direction: the start is the right edge right to left.
pub(crate) fn align_cols(style: &TextStyle, cols: u16, width: u16) -> u16 {
    let slack = cols.saturating_sub(width);
    match (style.text_align, style.direction) {
        (TextAlign::Center, _) => slack / 2,
        (TextAlign::End, Direction::Ltr)
        | (TextAlign::Start | TextAlign::Justify, Direction::Rtl) => slack,
        (TextAlign::End, Direction::Rtl)
        | (TextAlign::Start | TextAlign::Justify, Direction::Ltr) => 0,
    }
}

/// Measures text in whole cells, so a box sized by its content always lands on a cell boundary.
#[derive(Clone, Copy, Debug)]
pub struct CellMetrics {
    cell: CellSize,
}

impl CellMetrics {
    /// Metrics for a terminal whose cells stand for `cell` logical pixels.
    pub fn new(cell: CellSize) -> Self {
        Self { cell }
    }

    fn config(&self, max_width: f32, style: &TextStyle) -> WrapConfig {
        WrapConfig {
            // Taffy probes intrinsic width with an effectively unbounded available space; a column count derived from it would overflow, and the answer wanted there is "however wide it wants to be".
            max_cols: if max_width.is_finite() && max_width < 1.0e5 {
                self.cell.cols_in(max_width).max(1)
            } else {
                u16::MAX
            },
            wrap: style.text_wrap == TextWrap::Wrap,
            max_lines: style.clamp.map(|clamp| clamp.max.get()),
            ellipsis: style.clamp.is_some_and(|clamp| clamp.ellipsis),
        }
    }

    /// The wrapped lines of `text` under `style` at `max_width`. The painter calls this with the cell width of the box it actually got, so what it draws is what layout was told.
    pub fn lines(&self, text: &str, max_width: f32, style: &TextStyle, out: &mut Vec<WrappedLine>) {
        wrap(text, &self.config(max_width, style), out);
    }

    fn extent(
        &self,
        cased: &renderer_core::CasedText<'_>,
        max_width: f32,
        style: &TextStyle,
    ) -> (f32, f32) {
        // A line that never breaks takes its whole width whatever box it is offered, though it is drawn cut short in a box too narrow for it.
        let max_width = match style.text_wrap {
            TextWrap::NoWrap => f32::INFINITY,
            TextWrap::Wrap => max_width,
        };
        let mut lines = Vec::new();
        self.lines(&cased.text, max_width, style, &mut lines);
        let cols = lines.iter().map(|l| l.cols).max().unwrap_or(0);
        let (_, rows) = text_rows(&reach(cased.spans.as_deref(), &lines, self.cell));
        (
            cols as f32 * self.cell.width(),
            rows as f32 * self.cell.height(),
        )
    }

    fn ink(&self, text: &str, max_width: f32, style: &TextStyle) -> (f32, f32) {
        let mut lines = Vec::new();
        self.lines(text, max_width, style, &mut lines);
        if lines.iter().all(|line| line.cols == 0) {
            return (0.0, 0.0);
        }
        (0.0, lines.len() as f32 * self.cell.height())
    }
}

impl TextMetrics for CellMetrics {
    /// Spans change color and weight, never advance: every cell is one column wide whatever face it claims to be in, which is the one thing a terminal is strict about.
    fn measure(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> (f32, f32) {
        self.extent(&shown(text, spans, style, self.cell), max_width, style)
    }

    fn min_content(&self, text: &str, spans: Option<&[Span]>, style: &TextStyle) -> (f32, f32) {
        let cased = shown(text, spans, style, self.cell);
        let widest = cased
            .text
            .split_whitespace()
            .map(line_cols)
            .max()
            .unwrap_or(0);
        self.extent(&cased, f32::from(widest) * self.cell.width(), style)
    }

    fn ink_bounds(&self, text: &str, max_width: f32, style: &TextStyle) -> (f32, f32) {
        self.ink(&case_text(text, None, style).text, max_width, style)
    }

    fn line_height(&self, _font_size: f32) -> f32 {
        self.cell.height()
    }

    /// The painter's own wrap, alignment and rows: the first line's baseline at the bottom of the row its text is on, and each box set among the words standing there by its own baseline, from the column its stand-ins begin at.
    fn placement(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> TextPlacement {
        let cased = shown(text, spans, style, self.cell);
        let mut lines = Vec::new();
        self.lines(&cased.text, max_width, style, &mut lines);
        let spans = cased.spans.as_deref();
        let (rows, _) = text_rows(&reach(spans, &lines, self.cell));
        let cols = self.cell.cols_in(max_width);
        let mut boxes: Vec<Option<(f32, f32)>> = spans
            .unwrap_or(&[])
            .iter()
            .filter(|span| span.inline.is_some())
            .map(|_| None)
            .collect();
        let starts: Vec<usize> = spans
            .unwrap_or(&[])
            .iter()
            .filter(|span| span.inline.is_some())
            .map(|span| span.range.start as usize)
            .collect();
        for (line, &row) in lines.iter().zip(&rows) {
            let baseline = (row + 1) as f32 * self.cell.height();
            let start = align_cols(style, cols, line.cols);
            for (at, held) in boxes_on(spans, line) {
                let Some(slot) = starts.iter().position(|&start| start == at) else {
                    continue;
                };
                let col = start + line_cols(&cased.text[line.range.start..at]);
                boxes[slot] = Some((f32::from(col) * self.cell.width(), baseline - held.baseline));
            }
        }
        TextPlacement {
            baseline: rows.first().map_or(0, |&row| row + 1) as f32 * self.cell.height(),
            boxes,
        }
    }

    /// The painter's own wrap and alignment, without the clamp: a terminal draws the cells in the order they are written, each grapheme cluster as many columns wide as it takes.
    fn laid_lines(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> Vec<TextLine> {
        let cased = shown(text, spans, style, self.cell);
        let config = WrapConfig {
            max_lines: None,
            ..self.config(max_width, style)
        };
        let mut lines = Vec::new();
        wrap(&cased.text, &config, &mut lines);
        if cased.text.ends_with('\n') {
            let end = cased.text.len();
            lines.push(WrappedLine {
                range: end..end,
                cols: 0,
                ellipsized: false,
            });
        }
        let cols = self.cell.cols_in(max_width);
        let cell = self.cell.width();
        lines
            .into_iter()
            .map(|line| {
                let start = align_cols(style, cols, line.cols);
                TextLine::left_to_right(&cased, text, line.range, f32::from(start) * cell, |part| {
                    f32::from(grapheme_cols(part)) * cell
                })
            })
            .collect()
    }

    /// The cell under the point, found the way the painter lays the paragraph out: the same wrap, the same alignment inside the columns it was given.
    fn index_at(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
        (x, y): (f32, f32),
    ) -> Option<usize> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let cased = shown(text, spans, style, self.cell);
        let text = cased.text.as_ref();
        let mut lines = Vec::new();
        self.lines(text, max_width, style, &mut lines);
        let (rows, total) = text_rows(&reach(cased.spans.as_deref(), &lines, self.cell));
        let row = (y / self.cell.height()) as u32;
        if row >= total {
            return None;
        }
        let line = &lines[rows.iter().rposition(|&top| top <= row).unwrap_or(0)];
        let start = align_cols(style, self.cell.cols_in(max_width), line.cols);
        let target = (x / self.cell.width()) as u16;
        let mut col = start;
        for (offset, grapheme) in text[line.range.clone()].grapheme_indices(true) {
            let width = grapheme_cols(grapheme);
            if (col..col + width).contains(&target) {
                return Some(cased.source_index(line.range.start + offset));
            }
            col += width;
        }
        None
    }
}

#[cfg(test)]
#[path = "metrics.test.rs"]
mod tests;
