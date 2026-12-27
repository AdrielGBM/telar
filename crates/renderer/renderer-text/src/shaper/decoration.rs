//! Where the lines a style draws along its glyphs fall, measured from the shaped glyphs so each backend draws exactly what it shapes.

use cosmic_text::{LayoutGlyph, fontdb};
use geometry_core::Rect;
use renderer_core::{DecorationStyle, Paint, Span, TextStyle, WAVY_UNDERLINE_DEPTH};

use super::{TextShaper, make_cased_buffer, shown, styled_runs};

/// One line drawn along a stretch of glyphs: where it lies, in the coordinates of the rect the text was laid into, and its paint.
#[derive(Debug, Clone, PartialEq)]
pub struct DecorationStroke {
    /// The stroke's box.
    pub rect: Rect,
    /// What fills it.
    pub paint: Paint,
}

/// A face's own decoration lines, as fractions of its em: how far below the baseline its underline's top edge sits, how far above it its strike-through's top edge sits, and how thick each is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LineMetrics {
    underline_offset: f32,
    underline_thickness: f32,
    strikeout_offset: f32,
    strikeout_thickness: f32,
}

/// Faces that carry no `post` or `OS/2` metrics still get lines that read as an underline and a strike-through.
const FALLBACK_LINES: LineMetrics = LineMetrics {
    underline_offset: 0.1,
    underline_thickness: 0.06,
    strikeout_offset: 0.3,
    strikeout_thickness: 0.06,
};

impl TextShaper {
    /// The underlines and strike-throughs `text` laid into `rect` draws: one of each per line per stretch of glyphs whose style asks for it, placed from the baseline the glyphs sit on and snapped to the pixel grid `scale_factor` makes, as a document snaps them. Empty, without shaping anything, when nothing in the paragraph is decorated.
    pub fn decorations(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        rect: Rect,
        style: &TextStyle,
        scale_factor: f32,
    ) -> Vec<DecorationStroke> {
        let spans = spans.filter(|spans| !spans.is_empty());
        let spans_decorate = spans.is_some_and(|spans| {
            spans.iter().any(|span| {
                span.over.underline == Some(true) || span.over.strikethrough == Some(true)
            })
        });
        if (!style.decoration.is_drawn() && !spans_decorate)
            || text.is_empty()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return Vec::new();
        }
        self.sync_fonts();
        let cased = shown(&mut self.font_system, &mut self.matcher, text, spans, style);
        let run_styles: Vec<TextStyle> = match cased.spans.as_deref() {
            Some(spans) => styled_runs(&cased.text, spans, style)
                .into_iter()
                .map(|run| run.style)
                .collect(),
            None => Vec::new(),
        };
        let shift = self.baseline_shift(style) as f32;
        let laid = make_cased_buffer(
            &mut self.font_system,
            &mut self.matcher,
            &cased.text,
            cased.spans.as_deref(),
            rect,
            style,
        );
        let lifts = self.lifts(&laid, style);
        let mut stretches: Vec<(f32, Vec<LayoutGlyph>)> = Vec::new();
        for (line, run) in laid.buffer.layout_runs().enumerate() {
            let drop = lifts.get(line).map_or(0.0, |lift| lift.drop);
            for stretch in run.glyphs.chunk_by(|a, b| a.metadata == b.metadata) {
                stretches.push((run.line_y + shift + drop, stretch.to_vec()));
            }
        }
        drop(laid);

        let mut strokes = Vec::new();
        for (baseline, glyphs) in stretches {
            let run_style = match glyphs[0].metadata {
                0 => style,
                run => match run_styles.get(run - 1) {
                    Some(run_style) => run_style,
                    None => continue,
                },
            };
            let decoration = run_style.decoration;
            if !decoration.is_drawn() {
                continue;
            }
            let font = self.line_metrics(glyphs[0].font_id, glyphs[0].font_weight);
            let em = glyphs[0].font_size;
            let left = glyphs.iter().map(|g| g.x).fold(f32::INFINITY, f32::min);
            let right = glyphs
                .iter()
                .map(|g| g.x + g.w)
                .fold(f32::NEG_INFINITY, f32::max);
            if right <= left {
                continue;
            }
            let device = |logical: f32| (logical * scale_factor).round() / scale_factor;
            let paint = decoration.color.unwrap_or(run_style.color);
            let underline = decoration.underline.then(|| {
                let offset = decoration.offset.or_font(font.underline_offset * em);
                let thickness = decoration.thickness.or_font(font.underline_thickness * em);
                (baseline + offset, thickness)
            });
            let strikethrough = decoration.strikethrough.then(|| {
                let thickness = decoration.thickness.or_font(font.strikeout_thickness * em);
                (baseline - font.strikeout_offset * em, thickness)
            });
            for (top, thickness) in underline.into_iter().chain(strikethrough) {
                let thickness = device(thickness).max(1.0 / scale_factor);
                let along = Rect::new(rect.x + left, device(rect.y + top), right - left, thickness);
                match decoration.style {
                    DecorationStyle::Solid => strokes.push(DecorationStroke { rect: along, paint }),
                    DecorationStyle::Wavy => strokes.extend(
                        wave(along, scale_factor)
                            .into_iter()
                            .map(|rect| DecorationStroke { rect, paint }),
                    ),
                }
            }
        }
        strokes
    }

    fn line_metrics(&mut self, id: fontdb::ID, weight: fontdb::Weight) -> LineMetrics {
        if let Some(known) = self.line_metrics.get(&id) {
            return *known;
        }
        let measured = self
            .font_system
            .get_font(id, weight)
            .and_then(|font| {
                let metrics = font.as_swash().metrics(&[]);
                let em = f32::from(metrics.units_per_em);
                (em > 0.0 && metrics.stroke_size > 0.0).then_some(LineMetrics {
                    underline_offset: -metrics.underline_offset / em,
                    underline_thickness: metrics.stroke_size / em,
                    strikeout_offset: match metrics.strikeout_offset > 0.0 {
                        true => metrics.strikeout_offset / em,
                        false => FALLBACK_LINES.strikeout_offset,
                    },
                    strikeout_thickness: metrics.stroke_size / em,
                })
            })
            .unwrap_or(FALLBACK_LINES);
        self.line_metrics.insert(id, measured);
        measured
    }
}
/// The length of one wave, in thicknesses of the line.
const WAVE_LENGTH: f32 = 6.0;

/// A wavy line along `along` (a straight underline's rect), as the device-pixel steps of a triangle wave swinging [`WAVY_UNDERLINE_DEPTH`] thicknesses below it: drawn as rects, it is drawn by every backend that draws a straight one, at the pixel grid `scale_factor` makes.
fn wave(along: Rect, scale_factor: f32) -> Vec<Rect> {
    let pixel = 1.0 / scale_factor;
    let depth = along.height * WAVY_UNDERLINE_DEPTH;
    let length = (along.height * WAVE_LENGTH).max(pixel * 4.0);
    let drop_at = |x: f32| {
        let phase = (x / length).fract();
        let swing = 1.0 - (phase * 2.0 - 1.0).abs();
        ((swing * depth) * scale_factor).round() / scale_factor
    };
    let columns = (along.width * scale_factor).ceil().max(1.0) as usize;
    let mut steps: Vec<Rect> = Vec::new();
    for column in 0..columns {
        let x = column as f32 * pixel;
        let width = pixel.min(along.width - x);
        let y = along.y + drop_at(x);
        match steps.last_mut() {
            Some(last) if last.y == y && (last.x + last.width - (along.x + x)).abs() < 1e-3 => {
                last.width += width;
            }
            _ => steps.push(Rect::new(along.x + x, y, width, along.height)),
        }
    }
    steps
}
