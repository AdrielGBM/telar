//! [`TextShaper`]: the per-thread shaper, its caches, and the atlas every renderer on the thread shares.

use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, CacheKeyFlags, Color as CosmicColor, FontSystem, LayoutGlyph,
    Metrics, PhysicalGlyph, Shaping, Style, SwashCache, Wrap, fontdb,
};
use geometry_core::{Color, Rect};
use renderer_cache::{Cache, CacheStat, Policy, limits};
use renderer_core::{
    FontFamily, FontStyle, InlineBox, Paint, Raster, Span, TextAlign, TextStyle, TextWrap,
    WORD_JOINER,
};
use rustc_hash::FxHashSet;
use semantics_core::Direction;
use std::sync::Arc;

mod atlas;
mod baseline;
mod cache;
mod colr;
mod decoration;
mod faces;
mod inline;
mod layout;
#[cfg(test)]
#[path = "shaper.lines.test.rs"]
mod lines_tests;
mod metrics;
mod raster;
mod ruby;
#[cfg(test)]
#[path = "shaper.test.rs"]
mod tests;
mod unbroken;

pub use atlas::{ATLAS_SIZE, GlyphAtlas, GlyphInfo};
pub use cache::{TextCacheKey, make_text_cache_key, text_style_bits};
pub use colr::ColrGlyph;
pub use decoration::DecorationStroke;

use crate::fonts::{self, Fonts};
use faces::{FaceList, FaceMatcher};
use ruby::Laid;

use cache::{GlyphPositions, ShapingCacheKey};

/// Line height as a multiple of font size, applied uniformly at layout time. Exposed so widgets that vertically place text (e.g. centering a button label) center against the exact box the renderer uses.
pub const LINE_HEIGHT_FACTOR: f32 = 1.2;

/// The finest step a measured width is given in. A whole pixel left the box up to a pixel wider than the line drawn in it, all of it after the last glyph; this step is exact in an `f32` at any width a window has, so a box padded around the width and a width handed back to the text out of that box come back to it exactly, and a line measured to fit is never broken by float error.
const LAYOUT_UNIT: f32 = 1.0 / 64.0;

/// `width` rounded up to the next [`LAYOUT_UNIT`].
pub(crate) fn in_layout_units(width: f32) -> f32 {
    (width / LAYOUT_UNIT).ceil() * LAYOUT_UNIT
}

/// The fonts and cache bounds a shaper is built with.
pub struct TextShaperConfig {
    /// Bounds the composed-string raster cache. Whole [`Policy`] rather than a byte count so an app can also say how long a raster may sit idle and whether one sighting is enough to keep it.
    pub raster: Policy,
    /// Bounds the cache of shaped glyph positions.
    pub shaping: Policy,
    /// Which fonts the shaper loads and how the default face is chosen.
    pub font: renderer_core::FontConfig,
}

impl Default for TextShaperConfig {
    fn default() -> Self {
        Self {
            raster: limits::TEXT_RASTER,
            shaping: limits::TEXT_SHAPING,
            font: renderer_core::FontConfig::default(),
        }
    }
}

/// The per-thread shaper: cosmic-text, its caches, and the atlas every renderer on the thread samples.
pub struct TextShaper {
    font_system: FontSystem,
    swash_cache: SwashCache,
    /// Written only by the hardware backend, the only caller of `layout_glyphs`. Costs nothing until a glyph is packed.
    pub atlas: GlyphAtlas,
    // Composed strings as premultiplied RGBA. Admission-gated: a clock at `%H:%M:%S` mints a string a second no later frame will ask for, and text worth keeping is text something asked for twice.
    raster_cache: Cache<TextCacheKey, Arc<[u8]>>,
    shaping_cache: Cache<ShapingCacheKey, GlyphPositions>,
    measure_cache: Cache<(u64, u32, u32, u32), (f32, f32)>,
    placement_cache: Cache<(u64, u32, u32, u32), f32>,
    baseline_cache: Cache<(u32, u32), i32>,
    // Lets the software COLR fallback skip the buffer build and per-glyph lookup for plain UI text after the first evaluation. Symmetric with `blank_glyphs`.
    has_colr_cache: Cache<(u64, u32, u32, u32, u32), bool>,
    // So COLR rasterization does not re-read the font file on every atlas miss.
    colr_font_cache: Cache<fontdb::ID, Arc<(Vec<u8>, u32)>>,
    // Glyphs swash cannot rasterize that are not COLR either, skipped on later frames. Left unbounded, unlike the caches above: an entry is one `CacheKey`, the set is bounded by the glyph repertoire attempted, and evicting one buys 16 bytes in exchange for re-running a rasterization that already failed.
    blank_glyphs: FxHashSet<CacheKey>,
    // Computed lazily on first request and reused across frames.
    font_metrics_cache: Option<renderer_core::FontMetrics>,
    matcher: FaceMatcher,
    line_metrics: rustc_hash::FxHashMap<fontdb::ID, decoration::LineMetrics>,
    /// The [`fonts::faces_generation`] this shaper's database was cloned at.
    faces: u64,
    /// The families its default face is routed to: its own configuration's, kept when it takes faces another configuration loaded.
    families: Vec<String>,
}

/// The buffer line height in pixels for `style`: `line_height` (a multiple of font size) when set, else the natural `LINE_HEIGHT_FACTOR`. Shared by shaping and measuring so both reserve the same vertical space.
pub(crate) fn effective_line_height(style: &TextStyle) -> f32 {
    style.font_size * style.line_height.factor().unwrap_or(LINE_HEIGHT_FACTOR)
}

/// The cache-key flags `raster` implies. `PIXEL_FONT` makes swash round the fractional offset it bakes into the glyph image, and — because it rides in the [`CacheKey`] — keeps a pixel-grid glyph from sharing an atlas slot with the smooth raster of the same glyph at the same size.
fn raster_flags(raster: Raster) -> CacheKeyFlags {
    match raster {
        Raster::Smooth => CacheKeyFlags::empty(),
        Raster::Pixel => CacheKeyFlags::PIXEL_FONT,
    }
}

/// Where one shaped glyph lands, on the grid `raster` asks for.
///
/// [`LayoutGlyph::physical`] bins the fractional x into a quarter-pixel offset the rasterizer bakes into the glyph image. Putting a glyph on a whole pixel therefore means rounding the position *before* it is binned, not moving the result: the offset is part of the cache key, so the same glyph at x.25 and at x.0 are two different rasters rather than one raster in two places.
pub(crate) fn physical_glyph(
    glyph: &LayoutGlyph,
    offset: (f32, f32),
    scale: f32,
    raster: Raster,
) -> PhysicalGlyph {
    if raster == Raster::Smooth {
        return glyph.physical(offset, scale);
    }
    let x_offset = glyph.font_size * glyph.x_offset;
    let y_offset = glyph.font_size * glyph.y_offset;
    let (cache_key, x, y) = CacheKey::new(
        glyph.font_id,
        glyph.glyph_id,
        glyph.font_size * scale,
        (
            (glyph.x + x_offset).mul_add(scale, offset.0).round(),
            (glyph.y - y_offset).mul_add(scale, offset.1).round(),
        ),
        glyph.font_weight,
        glyph.cache_key_flags,
    );
    PhysicalGlyph { cache_key, x, y }
}

/// Coverage at or above this is ink, below it is background. Half, because a pixel the outline covers more than half of is one the artist would have filled.
const PIXEL_COVERAGE_THRESHOLD: u8 = 128;

/// Resolves one glyph pixel's coverage under `raster`: blended as the rasterizer produced it, or on/off.
pub(crate) fn resolve_coverage(alpha: u8, raster: Raster) -> u8 {
    match raster {
        Raster::Smooth => alpha,
        Raster::Pixel if alpha >= PIXEL_COVERAGE_THRESHOLD => u8::MAX,
        Raster::Pixel => 0,
    }
}

fn cosmic_align(align: TextAlign) -> Option<Align> {
    match align {
        // Start keeps cosmic-text's default, so no explicit per-line align is set.
        TextAlign::Start => None,
        TextAlign::Center => Some(Align::Center),
        TextAlign::End => Some(Align::End),
        TextAlign::Justify => Some(Align::Justified),
    }
}

/// The cosmic-text attributes one resolved style asks for, set where `list` says.
fn text_attrs<'a>(style: &TextStyle, list: &'a FaceList) -> Attrs<'a> {
    let mut attrs = Attrs::new()
        .family(list.family())
        .weight(list.weight())
        .style(cosmic_style(style.font_style));
    if !style.font_features.is_empty() {
        let mut features = cosmic_text::FontFeatures::new();
        for (tag, value) in style.font_features.iter() {
            features.set(cosmic_text::FeatureTag::new(&tag.bytes()), value);
        }
        attrs = attrs.font_features(features);
    }
    // Only when non-default, so unspaced text keeps cosmic-text's exact default shaping and the byte-golden. cosmic-text takes tracking in em and Telar gives it in pixels, so it is divided by the size it is shaped at.
    let tracking = match style.font_size > 0.0 {
        true => style.letter_spacing / style.font_size,
        false => 0.0,
    };
    match style.direction {
        Direction::Ltr if tracking == 0.0 => {}
        Direction::Ltr => attrs = attrs.letter_spacing(tracking),
        // cosmic-text keeps the runs it shaped by their text and attributes and not by their direction, so punctuation shaped left to right would be drawn in that order right to left too: tracking larger by the least a float can say keeps the two apart.
        Direction::Rtl => attrs = attrs.letter_spacing(tracking.next_up()),
    }
    if style.raster != Raster::Smooth {
        attrs = attrs.cache_key_flags(raster_flags(style.raster));
    }
    attrs
}

/// One run of a paragraph in one style: its text, its style, the reading set above it when it is a ruby base, and the box it stands for when it is a box set among the words.
struct StyledRun<'a> {
    text: &'a str,
    style: TextStyle,
    reading: Option<&'a str>,
    inline: Option<InlineBox>,
}

/// The paragraph cut into runs of one style each: every span in order, with the paragraph's own style filling the gaps between them.
fn styled_runs<'a>(text: &'a str, spans: &'a [Span], style: &TextStyle) -> Vec<StyledRun<'a>> {
    renderer_core::span_segments(text, spans)
        .map(|segment| {
            let (run_style, reading, inline) = match segment.span {
                Some((_, span)) => {
                    let over = span.over.over(style, geometry_core::Size::ZERO);
                    match span.inline {
                        Some(held) => (placeholder_style(over), None, Some(held)),
                        None => (over, span.ruby.as_deref(), None),
                    }
                }
                None => (style.clone(), None, None),
            };
            StyledRun {
                text: &text[segment.range],
                style: run_style,
                reading,
                inline,
            }
        })
        .collect()
}

/// The style the stand-in for a box set among a paragraph's words is shaped in, inside a run in `run_style`: the run's face and size, so its line keeps the metrics it would have, with nothing that spreads, cases or decorates letters, since the box is no letter.
fn placeholder_style(run_style: TextStyle) -> TextStyle {
    TextStyle {
        letter_spacing: 0.0,
        text_case: renderer_core::TextCase::AsWritten,
        decoration: renderer_core::TextDecoration::default(),
        ..run_style
    }
}

/// The paragraph as it is shaped: its text in the case its style shows it in, with every ruby base glued into one word (see [`renderer_core::CasedText::glued`]), each of its paragraphs opened by a mark saying the style's direction where its first strong letter would say the other, and the runs of a word read right to left parted where its font changes.
fn shown<'a>(
    font_system: &mut FontSystem,
    matcher: &mut FaceMatcher,
    text: &'a str,
    spans: Option<&'a [Span]>,
    style: &TextStyle,
) -> renderer_core::CasedText<'a> {
    let opened = renderer_core::case_text(text, spans, style)
        .glued()
        .opened_by(|paragraph| direction_mark(style.direction, paragraph));
    let changes = font_changes_in_a_word_read_right_to_left(font_system, matcher, &opened, style);
    opened.parted_by(RUN_PARTING, &changes)
}

/// What parts two runs of a word read right to left: a left-to-right mark embedded in it, one level deeper than its letters, so each run is a stretch of its own to the bidi, between two right-to-left marks, so a comma at the end of either run still reads with the word.
///
/// cosmic-text shapes a word a run of one font at a time and turns its glyphs round as a whole, which puts the runs of a word read right to left in each other's place: a bold word after the comma that follows it.
const RUN_PARTING: &str = "\u{200F}\u{202A}\u{200E}\u{202C}\u{200F}";

/// Where the font changes between two letters of one word that both read right to left: from one run to the next, or where a family of the list lacks a letter.
fn font_changes_in_a_word_read_right_to_left(
    font_system: &mut FontSystem,
    matcher: &mut FaceMatcher,
    shown: &renderer_core::CasedText<'_>,
    style: &TextStyle,
) -> Vec<usize> {
    let text: &str = &shown.text;
    let spans = shown.spans.as_deref().unwrap_or_default();
    if text.is_ascii()
        || (spans.is_empty() && matcher.list(style, font_system).is_settled())
        || !text.contains(reads_right_to_left)
    {
        return Vec::new();
    }
    let mut changes = Vec::new();
    let mut start = 0;
    let runs = styled_runs(text, spans, style);
    for alike in runs.chunk_by(|a, b| font_of(&a.style) == font_of(&b.style)) {
        let end = start + alike.iter().map(|run| run.text.len()).sum::<usize>();
        if start > 0 {
            changes.push(start);
        }
        let within = matcher.family_changes(&text[start..end], &alike[0].style, font_system);
        changes.extend(within.into_iter().map(|at| start + at));
        start = end;
    }
    changes.retain(|&at| {
        !text[..at].ends_with(char::is_whitespace) && !text[at..].starts_with(char::is_whitespace)
    });
    if changes.is_empty() {
        return changes;
    }
    let levels = unicode_bidi::BidiInfo::new(text, None).levels;
    changes.retain(|&at| levels[at - 1].is_rtl() && levels[at].is_rtl());
    changes
}

fn font_of(style: &TextStyle) -> (&FontFamily, u16, FontStyle) {
    (&style.font_family, style.font_weight, style.font_style)
}

/// The mark that makes cosmic-text read `paragraph` in `direction`, which it otherwise takes from the paragraph's first strong letter, left to right where there is none; `None` where that letter already says it.
///
/// A paragraph read right to left is opened by it too where it starts with anything but a letter of that direction, a number above all: cosmic-text drops the first run of a line that never wraps when that run reads against the line.
fn direction_mark(direction: Direction, paragraph: &str) -> Option<char> {
    match direction {
        Direction::Ltr => (unicode_bidi::get_base_direction(paragraph)
            == unicode_bidi::Direction::Rtl)
            .then_some(LEFT_TO_RIGHT_MARK),
        Direction::Rtl => {
            (!paragraph.starts_with(reads_right_to_left)).then_some(RIGHT_TO_LEFT_MARK)
        }
    }
}

fn reads_right_to_left(letter: char) -> bool {
    use unicode_bidi::BidiClass;
    matches!(
        unicode_bidi::bidi_class(letter),
        BidiClass::R | BidiClass::AL
    )
}

const LEFT_TO_RIGHT_MARK: char = '\u{200E}';
const RIGHT_TO_LEFT_MARK: char = '\u{200F}';

/// Shapes `text` into `rect`, fitting each reading its spans carry to its base first, so a base its reading widens is laid out that wide.
fn shape_buffer(
    font_system: &mut FontSystem,
    matcher: &mut FaceMatcher,
    text: &str,
    spans: Option<&[Span]>,
    rect: Rect,
    style: &TextStyle,
) -> Laid {
    let readings: Vec<ruby::Reading> = match spans {
        Some(spans) if spans.iter().any(|span| span.ruby.is_some()) => {
            styled_runs(text, spans, style)
                .iter()
                .enumerate()
                .filter_map(|(run, styled)| {
                    styled.reading.map(|reading| {
                        ruby::fit_reading(
                            font_system,
                            matcher,
                            run + 1,
                            styled.text,
                            &styled.style,
                            reading,
                        )
                    })
                })
                .collect()
        }
        _ => Vec::new(),
    };
    let boxes: Vec<inline::Placeholder> = match spans {
        Some(spans) if spans.iter().any(|span| span.inline.is_some()) => {
            styled_runs(text, spans, style)
                .iter()
                .enumerate()
                .filter_map(|(run, styled)| {
                    let held = styled.inline?;
                    Some(inline::fit_placeholder(
                        font_system,
                        matcher,
                        run + 1,
                        styled.text,
                        &styled.style,
                        held,
                    ))
                })
                .collect()
        }
        _ => Vec::new(),
    };
    let buffer = build_buffer(
        font_system,
        matcher,
        text,
        spans,
        rect,
        style,
        &readings,
        &boxes,
    );
    Laid {
        buffer,
        readings,
        boxes,
        kept: None,
    }
}

/// Shapes `text` into `rect`, each base among `readings` widened by its reading's spacing, and each stand-in among `boxes` spread to its box's width.
#[allow(clippy::too_many_arguments)]
fn build_buffer(
    font_system: &mut FontSystem,
    matcher: &mut FaceMatcher,
    text: &str,
    spans: Option<&[Span]>,
    rect: Rect,
    style: &TextStyle,
    readings: &[ruby::Reading],
    boxes: &[inline::Placeholder],
) -> Buffer {
    // `>` rather than `<=` negated, so a NaN size is refused too.
    if !(style.font_size > 0.0 && effective_line_height(style) > 0.0) {
        // cosmic-text refuses to lay a line out at no height. A size of nothing — a fraction of a surface not measured yet, a line height of zero — is text that takes no room and draws nothing, so the buffer is left empty.
        return Buffer::new(font_system, Metrics::new(1.0, 1.0));
    }
    let font_size = style.font_size;
    let metrics = Metrics::new(font_size, effective_line_height(style));
    let mut buffer = Buffer::new(font_system, metrics);
    // A line that must not break still keeps the box's width, so it is aligned in the box it is drawn in, as a document aligns `white-space: nowrap` text; with no width cosmic-text aligns a line in its own width, which is no alignment at all.
    if style.text_wrap == TextWrap::NoWrap {
        buffer.set_wrap(Wrap::None);
    }
    buffer.set_size(
        Some(rect.width).filter(|width| width.is_finite()),
        Some(rect.height),
    );
    let list = matcher.list(style, font_system);
    let attrs = text_attrs(style, &list);
    let runs = match spans.filter(|s| !s.is_empty()) {
        None => Vec::new(),
        Some(spans) => styled_runs(text, spans, style),
    };
    let lists: Vec<Arc<FaceList>> = runs
        .iter()
        .map(|run| matcher.list(&run.style, font_system))
        .collect();
    // `set_text` rather than a one-span `set_rich_text`: the same call underneath, but this is the one the byte-exact software golden was recorded against.
    match runs.is_empty() {
        true => buffer.set_text(text, &attrs, Shaping::Advanced, None),
        false => {
            let mut resolved: Vec<(&str, Attrs<'_>)> = Vec::with_capacity(runs.len());
            for (run, styled) in runs.iter().enumerate() {
                let run_style = &styled.style;
                let mut run_attrs = text_attrs(run_style, &lists[run]).metadata(run + 1);
                if run_style.font_size != style.font_size
                    && run_style.font_size > 0.0
                    && effective_line_height(run_style) > 0.0
                {
                    run_attrs = run_attrs.metrics(Metrics::new(
                        run_style.font_size,
                        effective_line_height(run_style),
                    ));
                }
                if let Paint::Solid(color) = run_style.color {
                    run_attrs = run_attrs.color(to_cosmic_color(color));
                }
                let spacing = ruby::spacing_of(readings, run + 1);
                let spread = match inline::placeholder_of(boxes, run + 1) {
                    Some(placeholder) => Some(placeholder.spacing),
                    None if spacing > 0.0 && run_style.font_size > 0.0 => {
                        Some((run_style.letter_spacing + spacing) / run_style.font_size)
                    }
                    None => None,
                };
                if let Some(spread) = spread {
                    let spread = run_attrs.clone().letter_spacing(spread);
                    // Every glyph but the joiners holding a base together, or a box to its word, takes the spacing, so a reading wider than its base spreads the base's letters rather than the gaps between words.
                    for (at, letter) in styled.text.char_indices() {
                        let piece = &styled.text[at..at + letter.len_utf8()];
                        let piece_attrs = match letter {
                            WORD_JOINER => run_attrs.clone(),
                            _ => spread.clone(),
                        };
                        resolved.push((piece, piece_attrs));
                    }
                    continue;
                }
                resolved.push((styled.text, run_attrs));
            }
            buffer.set_rich_text(resolved, &attrs, Shaping::Advanced, None);
        }
    }
    // Alignment shifts glyph x within the line box, so it is applied before shaping to bake positions in.
    if let Some(a) = cosmic_align(style.text_align) {
        for line in buffer.lines.iter_mut() {
            line.set_align(Some(a));
        }
    }
    buffer.shape_until_scroll(font_system, false);
    matcher.settle_fallbacks(&mut buffer, font_system, |metadata| match metadata {
        0 => &*list,
        run => &*lists[run - 1],
    });
    buffer
}

/// `spans` cut to the first `len` bytes, for a paragraph the clamp has truncated. Without this a clamped mixed paragraph would carry ranges reaching past the text it now holds; a base the cut reaches into loses its reading, which reads the whole base.
fn clip_spans(spans: Option<&[Span]>, len: usize) -> Option<Vec<Span>> {
    let spans = spans?;
    Some(
        spans
            .iter()
            .filter(|s| (s.range.start as usize) < len)
            .map(|s| Span {
                range: s.range.start..s.range.end.min(len as u32),
                ruby: s.ruby.clone().filter(|_| s.range.end as usize <= len),
                ..s.clone()
            })
            .collect(),
    )
}

/// Where each logical line of `buffer` starts in the text it was shaped from.
fn line_offsets(buffer: &Buffer) -> Vec<usize> {
    buffer
        .lines
        .iter()
        .scan(0, |offset, line| {
            let start = *offset;
            *offset += line.text().len() + line.ending().as_str().len();
            Some(start)
        })
        .collect()
}

/// The byte, in the text `laid` was shaped from before a clamp cut its lines short, of the glyph under `(x, y)`, each line `line_height` tall below the room `lifts` makes above it for its readings: a press on a reading lands in that room, over its base, and answers with the base's glyph under it.
fn glyph_index_at(
    laid: &Laid,
    lifts: &[ruby::Lift],
    line_height: f32,
    (x, y): (f32, f32),
) -> Option<usize> {
    let offsets = line_offsets(&laid.buffer);
    let run = laid
        .buffer
        .layout_runs()
        .zip(
            lifts
                .iter()
                .copied()
                .chain(std::iter::repeat(ruby::Lift::default())),
        )
        .find(|(run, lift)| {
            let bottom = run.line_top + lift.drop + line_height + lift.below;
            y >= run.line_top + lift.drop - lift.grow && y < bottom
        })
        .map(|(run, _)| run)?;
    let glyph = run
        .glyphs
        .iter()
        .find(|glyph| x >= glyph.x && x < glyph.x + glyph.w)?;
    let shown = offsets[run.line_i] + glyph.start;
    Some(
        laid.kept
            .as_ref()
            .map_or(shown, |kept| kept.source_index(shown)),
    )
}

/// cosmic-text reports glyph offsets within each logical line, so every visual line's start is shifted past the lines and line endings before it.
fn visual_line_starts(buffer: &Buffer) -> Vec<usize> {
    let line_offsets = line_offsets(buffer);
    buffer
        .layout_runs()
        .map(|run| {
            let within_line = run.glyphs.iter().map(|glyph| glyph.start).min();
            line_offsets[run.line_i] + within_line.unwrap_or(0)
        })
        .collect()
}

/// Shapes `text` into `rect` as it is shown (see [`shown`]), clamped as [`make_cased_buffer`] clamps it.
fn make_buffer(
    font_system: &mut FontSystem,
    matcher: &mut FaceMatcher,
    text: &str,
    spans: Option<&[Span]>,
    rect: Rect,
    style: &TextStyle,
) -> Laid {
    let cased = shown(font_system, matcher, text, spans, style);
    make_cased_buffer(
        font_system,
        matcher,
        &cased.text,
        cased.spans.as_deref(),
        rect,
        style,
    )
}

/// Shapes `text` into `rect`, then applies `max_lines`/`ellipsis` clamping: cosmic-text has no public ellipsis, so a clamped overflow is truncated at the start of the first dropped visual line, and (with ellipsis) `…` is appended and characters are dropped until it fits. Text that never breaks is clamped by [`unbroken::clamp`], which also cuts each line too long for `rect`.
fn make_cased_buffer(
    font_system: &mut FontSystem,
    matcher: &mut FaceMatcher,
    text: &str,
    spans: Option<&[Span]>,
    rect: Rect,
    style: &TextStyle,
) -> Laid {
    let Some(clamp) = style.clamp else {
        return shape_buffer(font_system, matcher, text, spans, rect, style);
    };
    // A buffer lists no line that starts below its height, and the box of a clamped text is as tall as the lines it keeps: shaped into that box, no line would seem to be left over.
    let rect = Rect {
        height: f32::INFINITY,
        ..rect
    };
    let laid = shape_buffer(font_system, matcher, text, spans, rect, style);
    if style.text_wrap == TextWrap::NoWrap {
        return unbroken::clamp(font_system, matcher, text, spans, rect, style, clamp, laid);
    }
    let line_starts = visual_line_starts(&laid.buffer);
    let max = clamp.max_lines();
    if line_starts.len() <= max {
        return laid;
    }
    let cut = line_starts[max].min(text.len());
    let head = text[..cut].trim_end();
    if !clamp.ellipsis {
        let clipped = clip_spans(spans, head.len());
        return shape_buffer(font_system, matcher, head, clipped.as_deref(), rect, style);
    }
    // Appends `…`, dropping trailing chars until the result fits. The `…` takes the paragraph's own style, as CSS gives it the block's, and the spans are cut to what survives.
    let mut end = head.len();
    loop {
        let candidate = format!("{}\u{2026}", &head[..end]);
        let clipped = clip_spans(spans, end);
        let b = shape_buffer(
            font_system,
            matcher,
            &candidate,
            clipped.as_deref(),
            rect,
            style,
        );
        if b.buffer.layout_runs().count() <= max {
            return b;
        }
        if end == 0 {
            return b;
        }
        end -= 1;
        while end > 0 && !head.is_char_boundary(end) {
            end -= 1;
        }
        while end > 0 && head.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
    }
}

/// The cosmic-text slant for a style's [`FontStyle`]. `Oblique` was modeled by the shaper all along and unreachable from the vocabulary until it stopped being a boolean.
fn cosmic_style(font_style: FontStyle) -> Style {
    match font_style {
        FontStyle::Normal => Style::Normal,
        FontStyle::Italic => Style::Italic,
        FontStyle::Oblique => Style::Oblique,
    }
}

fn to_cosmic_color(color: Color) -> CosmicColor {
    let [r, g, b, a] = color.to_rgba8();
    CosmicColor::rgba(r, g, b, a)
}

pub(crate) fn from_cosmic_color(color: CosmicColor) -> Color {
    Color::rgba(
        color.r() as f32 / 255.0,
        color.g() as f32 / 255.0,
        color.b() as f32 / 255.0,
        color.a() as f32 / 255.0,
    )
}

impl TextShaper {
    /// A shaper with the default [`TextShaperConfig`].
    pub fn new() -> Self {
        Self::with_config(TextShaperConfig::default())
    }

    /// A shaper built with `config`'s fonts and cache bounds.
    pub fn with_config(config: TextShaperConfig) -> Self {
        let TextShaperConfig {
            raster,
            shaping,
            font,
        } = config;
        Self::in_fonts(&fonts::install(font), raster, shaping)
    }

    /// A shaper over faces already installed, for the measuring shaper: it shapes in whatever the process shapes in, so it has no configuration of its own to offer beyond the cache budgets.
    pub(crate) fn with_fonts(fonts: &Fonts) -> Self {
        let defaults = TextShaperConfig::default();
        Self::in_fonts(fonts, defaults.raster, defaults.shaping)
    }

    fn in_fonts(fonts: &Fonts, raster: Policy, shaping: Policy) -> Self {
        Self {
            font_system: fonts.font_system(),
            faces: fonts.faces(),
            families: fonts.families().to_vec(),
            swash_cache: SwashCache::new(),
            atlas: GlyphAtlas::new(),
            raster_cache: Cache::new(raster, |pixels| pixels.len()),
            shaping_cache: Cache::new(shaping, |positions| {
                positions
                    .len()
                    .saturating_mul(size_of::<(CacheKey, i32, i32)>())
            }),
            measure_cache: Cache::new(limits::TEXT_MEASURE, |_| limits::SMALL_ENTRY_BYTES),
            placement_cache: Cache::new(limits::TEXT_MEASURE, |_| limits::SMALL_ENTRY_BYTES),
            baseline_cache: Cache::new(limits::TEXT_MEASURE, |_| limits::SMALL_ENTRY_BYTES),
            has_colr_cache: Cache::new(limits::TEXT_HAS_COLR, |_| limits::SMALL_ENTRY_BYTES),
            colr_font_cache: Cache::new(limits::FONT_FILE, |font| font.0.len()),
            blank_glyphs: FxHashSet::default(),
            font_metrics_cache: None,
            matcher: FaceMatcher::new(fonts.declared_weights()),
            line_metrics: rustc_hash::FxHashMap::default(),
        }
    }

    /// Drops every raster, shaped run and measurement nothing has asked for within its idle horizon, and the glyph masks if they have outgrown their ceiling.
    ///
    /// The caches sweep themselves as they are used, which covers a running shell but not one that has stopped drawing — with no frames there are no accesses, and no access is a chance to reclaim. Call this when the app knows it has gone quiet.
    pub fn sweep_idle(&mut self) {
        self.raster_cache.sweep();
        self.shaping_cache.sweep();
        self.measure_cache.sweep();
        self.placement_cache.sweep();
        self.baseline_cache.sweep();
        self.has_colr_cache.sweep();
        self.colr_font_cache.sweep();
        self.trim_glyph_rasters();
    }

    /// What every cache this shaper owns is holding, for a census something outside the renderer can read.
    ///
    /// Counted from the caches themselves on each call, never tracked alongside them, so no number here can drift from what is true. The atlas and `swash_cache` are measured by hand — neither is a [`Cache`] — and the atlas reads zero on a software-only process, which is the point of it being lazy.
    pub fn cache_stats(&self) -> Vec<CacheStat> {
        let glyph_bytes: usize = self
            .swash_cache
            .image_cache
            .values()
            .flatten()
            .map(|image| image.data.len())
            .sum();
        vec![
            self.raster_cache.stat("text.raster"),
            self.shaping_cache.stat("text.shaping"),
            self.measure_cache.stat("text.measure"),
            self.placement_cache.stat("text.placement"),
            self.baseline_cache.stat("text.baseline"),
            self.has_colr_cache.stat("text.has_colr"),
            self.colr_font_cache.stat("text.font_file"),
            CacheStat {
                name: "text.glyph_raster",
                bytes: glyph_bytes,
                entries: self.swash_cache.image_cache.len(),
                capacity: limits::GLYPH_RASTER_BUDGET_BYTES,
            },
            CacheStat {
                name: "text.atlas",
                // What the glyphs have written, not the plane they were written into: the plane is `mmap`'d zero pages that cost nothing until touched, and counting it made the census claim more memory than the process had.
                bytes: self.atlas.packed_bytes(),
                entries: self.atlas.glyph_count(),
                capacity: self.atlas.reserved_bytes(),
            },
        ]
    }

    /// Empties cosmic-text's glyph caches once the rasterized masks pass [`limits::GLYPH_RASTER_BUDGET_BYTES`].
    ///
    /// `SwashCache` is two `HashMap`s cosmic-text never evicts from. The hardware backend prunes it in passing — packing a glyph into a full atlas removes the evicted key — but the software backend, which reaches it through `Buffer::draw`, has nothing that ever removes anything. Left alone it grows with every distinct (glyph, size, subpixel bin) a session ever draws.
    ///
    /// All or nothing, because cosmic-text records no recency: with no way to tell a hot glyph from a cold one, evicting a chosen few would be guessing. Clearing costs re-rasterizing the glyphs still in use, which is why the ceiling sits far above what a shell actually holds and why this only ever runs from an idle sweep.
    fn trim_glyph_rasters(&mut self) {
        let resident: usize = self
            .swash_cache
            .image_cache
            .values()
            .flatten()
            .map(|image| image.data.len())
            .sum();
        if resident > limits::GLYPH_RASTER_BUDGET_BYTES {
            self.swash_cache.image_cache.clear();
            self.swash_cache.outline_command_cache.clear();
        }
    }
}

impl Default for TextShaper {
    fn default() -> Self {
        Self::new()
    }
}

impl TextShaper {
    /// Takes every face added to the process's database since this shaper was built, and forgets whatever it worked out without them.
    ///
    /// A `Stack` resolved to its second member because the first had no face must resolve again once the first has one, and a string shaped or rasterized in the fallback must be shaped again, so every cache keyed by text and style goes. Glyph rasters and the atlas stay: they are keyed by face id, and a face already loaded keeps its id.
    pub fn sync_fonts(&mut self) {
        if fonts::faces_generation() == self.faces {
            return;
        }
        let fonts = fonts::installed();
        self.faces = fonts.faces();
        self.font_system = fonts.font_system_routed(&self.families);
        self.raster_cache.clear();
        self.shaping_cache.clear();
        self.measure_cache.clear();
        self.placement_cache.clear();
        self.baseline_cache.clear();
        self.has_colr_cache.clear();
        self.blank_glyphs.clear();
        self.font_metrics_cache = None;
        self.matcher = FaceMatcher::new(fonts.declared_weights());
        self.line_metrics.clear();
    }
}

impl TextShaper {
    /// Whether `family` resolves to an installed face, asked of the database this shaper already loaded.
    ///
    /// The same query the sans-serif routing above makes. Exposed because the alternative an application reaches for is a second `fontdb::Database::load_system_fonts()`, which is a full font scan to answer a question this one can answer for free — and a second database that can disagree with the one the text is actually shaped in.
    pub fn family_available(&mut self, family: &str) -> bool {
        self.sync_fonts();
        let family = FontFamily::Named(family.into());
        self.matcher.exists(&family, self.font_system.db())
    }
}
