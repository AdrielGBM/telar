//! The clamp of text that never breaks: its lines are the ones its author wrote, so a line too long for its box is cut short where the box ends rather than at a break.

use std::ops::Range;
use std::sync::Arc;

use cosmic_text::FontSystem;
use geometry_core::Rect;
use renderer_core::{Clamp, Span, TextStyle};

use super::ruby::Laid;
use super::{clip_spans, line_offsets, shape_buffer};

const ELLIPSIS: char = '\u{2026}';

/// Where the pieces of a paragraph a clamp kept stand in the text shaped from them, once it cut a line short in the middle of the paragraph: each piece's start in the shaped text with the bytes of the paragraph it holds, in order, and the place among the paragraph's boxes of each box it kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Kept {
    pieces: Vec<(usize, Range<usize>)>,
    boxes: Vec<usize>,
}

impl Kept {
    /// The byte of the paragraph a byte of the shaped text stands for; one in the ellipsis that ends a piece stands for the end of what the piece holds.
    pub(super) fn source_index(&self, shown: usize) -> usize {
        self.pieces
            .iter()
            .rev()
            .find(|(start, _)| *start <= shown)
            .map_or(shown, |(start, source)| {
                (source.start + (shown - start)).min(source.end)
            })
    }

    /// The place among the paragraph's boxes of the box shaped `at`th.
    pub(super) fn box_at(&self, at: usize) -> usize {
        self.boxes[at]
    }
}

/// `laid`, which is `text` shaped into `rect`, clamped as text that never breaks is: the lines past `clamp`'s limit dropped and, with its ellipsis, every line kept that runs past `rect`'s width, and the last one kept where lines were dropped, cut short to end in `…` within that width, as a document cuts each line it would let overflow.
#[allow(clippy::too_many_arguments)]
pub(super) fn clamp(
    font_system: &mut FontSystem,
    family_availability: &mut rustc_hash::FxHashMap<Arc<str>, bool>,
    text: &str,
    spans: Option<&[Span]>,
    rect: Rect,
    style: &TextStyle,
    clamp: Clamp,
    laid: Laid,
) -> Laid {
    let lines = authored_lines(&laid);
    let max = clamp.max_lines();
    let dropped = lines.len() > max;
    if !clamp.ellipsis {
        if !dropped {
            return laid;
        }
        let head = text[..lines[max].start].trim_end();
        let clipped = clip_spans(spans, head.len());
        return shape_buffer(
            font_system,
            family_availability,
            head,
            clipped.as_deref(),
            rect,
            style,
        );
    }
    let widths = line_widths(&laid, lines.len());
    let kept = lines.len().min(max);
    let marked: Vec<bool> = (0..kept)
        .map(|line| widths[line] > rect.width || (dropped && line + 1 == kept))
        .collect();
    if !marked.contains(&true) {
        return laid;
    }
    let mut measure = |piece: &Range<usize>| {
        let (shown, shown_spans, _) = assemble(text, spans, &[(piece.clone(), true)]);
        let laid = shape_buffer(
            font_system,
            family_availability,
            &shown,
            shown_spans.as_deref(),
            Rect::new(0.0, 0.0, f32::INFINITY, rect.height),
            style,
        );
        widest(&laid)
    };
    let pieces: Vec<(Range<usize>, bool)> = lines[..kept]
        .iter()
        .zip(marked)
        .map(|(line, mark)| match mark {
            true => (cut(text, line, rect.width, &mut measure), true),
            false => (line.clone(), false),
        })
        .collect();
    let (shown, shown_spans, held) = assemble(text, spans, &pieces);
    let mut clamped = shape_buffer(
        font_system,
        family_availability,
        &shown,
        shown_spans.as_deref(),
        rect,
        style,
    );
    clamped.kept = Some(held);
    clamped
}

/// The bytes of each line of the paragraph `laid` was shaped from, its line ending left out.
fn authored_lines(laid: &Laid) -> Vec<Range<usize>> {
    laid.buffer
        .lines
        .iter()
        .zip(line_offsets(&laid.buffer))
        .map(|(line, start)| start..start + line.text().len())
        .collect()
}

/// How wide each of the `count` lines of `laid` is drawn.
fn line_widths(laid: &Laid, count: usize) -> Vec<f32> {
    let mut widths = vec![0.0_f32; count];
    for run in laid.buffer.layout_runs() {
        widths[run.line_i] = widths[run.line_i].max(run.line_w);
    }
    widths
}

fn widest(laid: &Laid) -> f32 {
    laid.buffer
        .layout_runs()
        .map(|run| run.line_w)
        .fold(0.0, f32::max)
}

/// The longest start of `line` that, its trailing spaces dropped and `…` after it, `measure` finds no wider than `room`: none of it where not even the `…` fits.
fn cut(
    text: &str,
    line: &Range<usize>,
    room: f32,
    measure: &mut impl FnMut(&Range<usize>) -> f32,
) -> Range<usize> {
    let trimmed = |end: usize| line.start..line.start + text[line.start..end].trim_end().len();
    let ends: Vec<usize> = (line.start..=line.end)
        .filter(|&at| text.is_char_boundary(at))
        .collect();
    let fits = ends.partition_point(|&end| measure(&trimmed(end)) <= room);
    trimmed(ends[fits.saturating_sub(1)])
}

/// The text shaped from `pieces` of `text`, one line each, each marked ending in `…`; `spans` moved onto the bytes they cover there, a reading kept only over a base kept whole; and where each piece and each box kept came from.
fn assemble(
    text: &str,
    spans: Option<&[Span]>,
    pieces: &[(Range<usize>, bool)],
) -> (String, Option<Vec<Span>>, Kept) {
    let mut shown = String::new();
    let mut kept = Kept::default();
    for (piece, mark) in pieces {
        if !kept.pieces.is_empty() {
            shown.push('\n');
        }
        kept.pieces.push((shown.len(), piece.clone()));
        shown.push_str(&text[piece.clone()]);
        if *mark {
            shown.push(ELLIPSIS);
        }
    }
    let within = |range: &Range<u32>, piece: &Range<usize>| {
        piece.start <= range.start as usize && range.end as usize <= piece.end
    };
    kept.boxes = spans
        .unwrap_or_default()
        .iter()
        .filter(|span| span.inline.is_some())
        .enumerate()
        .filter(|(_, span)| {
            kept.pieces
                .iter()
                .any(|(_, piece)| within(&span.range, piece))
        })
        .map(|(at, _)| at)
        .collect();
    let spans = spans.map(|spans| {
        spans
            .iter()
            .flat_map(|span| {
                kept.pieces.iter().filter_map(move |(at, piece)| {
                    let start = (span.range.start as usize).max(piece.start);
                    let end = (span.range.end as usize).min(piece.end);
                    let moved = |byte: usize| (at + byte - piece.start) as u32;
                    (start < end).then(|| Span {
                        range: moved(start)..moved(end),
                        ruby: span.ruby.clone().filter(|_| within(&span.range, piece)),
                        ..span.clone()
                    })
                })
            })
            .collect()
    });
    (shown, spans, kept)
}

#[cfg(test)]
#[path = "unbroken.test.rs"]
mod tests;
