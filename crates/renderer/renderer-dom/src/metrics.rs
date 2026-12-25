//! How wide a string is, asked of the browser that will draw it.
//!
//! Taffy still runs on this target — its rects are what hit-testing, scrolling and anchored overlays read, and what a parity test compares the browser's own layout against. For those numbers to mean anything, the measurer has to agree with whatever will actually render the text, so it asks a 2D canvas rather than shaping glyphs from a font file the page would then not use.

use renderer_core::{Span, TextLine, TextMetrics, TextPlacement, TextStyle, TextWrap, case_text};
use semantics_core::Direction;
use wasm_bindgen::JsCast;

// Here rather than in the measurer, so the measurer stays a unit struct and satisfies the `Send + Sync` its runtime slot is declared with — which on a single-threaded target means nothing, but has to be true for it to be installed at all.
reactive_local::dropless_thread_local! {
    static CONTEXT: released Option<web_sys::CanvasRenderingContext2d> = const { None };
    /// A face's line box, which is a property of the face and the size and of nothing a paragraph does.
    static LINE_BOXES: released rustc_hash::FxHashMap<String, f32> = rustc_hash::FxHashMap::default();
    /// Widths measured with a laid-out probe, by the style's CSS and the text: see [`needs_probe`].
    static PROBED: released rustc_hash::FxHashMap<(String, String), f32> = rustc_hash::FxHashMap::default();
}

fn with_context<R>(f: impl FnOnce(&web_sys::CanvasRenderingContext2d) -> R) -> Option<R> {
    CONTEXT.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = make_context();
        }
        slot.as_ref().map(f)
    })
}

/// What the page's own reset says of the fonts it draws, for text measured outside it: a bold the browser makes up is wider than the face it thickens.
const NO_MADE_UP_BOLD: &str = "font-synthesis:style";

fn make_context() -> Option<web_sys::CanvasRenderingContext2d> {
    let document = web_sys::window()?.document()?;
    let canvas = document
        .create_element("canvas")
        .ok()?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .ok()?;
    canvas.set_attribute("style", NO_MADE_UP_BOLD).ok()?;
    // In the head, where nothing is drawn or read out: a canvas outside the document takes no style of its own, so Firefox measured the bold it would have made up.
    document.head()?.append_child(canvas.as_ref()).ok()?;
    canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<web_sys::CanvasRenderingContext2d>()
        .ok()
}

/// The `font` shorthand a 2D context takes, from a Telar text style.
fn font_of(style: &TextStyle) -> String {
    font_at(style, style.font_size)
}

/// The `font` shorthand for `style` at `size`.
fn font_at(style: &TextStyle, size: f32) -> String {
    // The canvas `font` shorthand takes the same family-list grammar CSS does, so the DOM's own serializer is the measurer's too — the two have to agree on what a generic resolves to, or the number this reports is for a face the page will not draw.
    let family = crate::paint::font_family_list(&style.font_family)
        .unwrap_or_else(|| "sans-serif".to_string());
    let slant = if style.font_style == renderer_core::FontStyle::Normal {
        ""
    } else {
        "italic "
    };
    format!("{slant}{} {size}px {family}", style.font_weight)
}

/// The `font` a canvas measures `style` in, and what to scale its answers by. Firefox snaps the size a canvas `font` names to a whole pixel, measuring 71.5px text as 72px text, while its document takes the advances of the whole size below and scales them to the size it is given; measured at that whole size and scaled, the two agree, and a browser that measures any size exactly loses nothing to the scaling.
fn canvas_font(style: &TextStyle) -> (String, f32) {
    let whole = style.font_size.floor().max(1.0);
    (font_at(style, whole), style.font_size / whole)
}

/// Whether measuring `style` needs a laid-out element rather than a canvas: a canvas `font` carries family, size, weight and slant, and nothing sets the axes or the OpenType features on it. Not even `wght`: standing it in for the weight would choose another face of the family, or move no axis at all in one whose `@font-face` names one weight.
fn needs_probe(style: &TextStyle) -> bool {
    !style.font_features.is_empty() || !style.font_variations.is_empty()
}

/// Everything about `style` a laid-out probe needs beyond the `font` shorthand.
fn probe_settings(style: &TextStyle) -> String {
    format!(
        "font-variation-settings:{};font-feature-settings:{}",
        style.font_variations.to_css(),
        style.font_features.to_css()
    )
}

/// How wide `text` is in `style`, tracking included. Tracking follows every character, the last one too, as CSS and the GPU shaper both apply it: a line tracked tight ends that much short of its last glyph's advance.
pub(crate) fn width_of(text: &str, style: &TextStyle) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    if needs_probe(style) {
        return probed_width(text, style) + style.letter_spacing * text.chars().count() as f32;
    }
    with_context(|ctx| {
        let (font, scale) = canvas_font(style);
        ctx.set_font(&font);
        ctx.measure_text(text)
            .map(|m| m.width() as f32 * scale)
            .unwrap_or(0.0)
    })
    .unwrap_or(0.0)
        + style.letter_spacing * text.chars().count() as f32
}

/// How wide `text` comes out when the browser lays it out in `style`, asked of a hidden element and kept: the one way to measure axes and features a canvas cannot be told about.
fn probed_width(text: &str, style: &TextStyle) -> f32 {
    let key = (
        format!("{};{}", font_of(style), probe_settings(style)),
        text.to_owned(),
    );
    if let Some(known) = PROBED.with(|cache| cache.borrow().get(&key).copied()) {
        return known;
    }
    let measured = laid_out(&font_of(style), &probe_settings(style), text)
        .map(|(width, _)| width)
        .unwrap_or(0.0);
    PROBED.with(|cache| {
        let mut cache = cache.borrow_mut();
        // An axis animated through a range measures every word at every step it passes; kept whole, that is a cache that only grows.
        if cache.len() >= PROBED_CAPACITY {
            cache.clear();
        }
        cache.insert(key, measured);
    });
    measured
}

const PROBED_CAPACITY: usize = 4096;

/// A line box, which CSS derives from the font size unless something says otherwise.
fn line_height(style: &TextStyle) -> f32 {
    match style.line_height {
        renderer_core::LineHeight::Times(factor) => style.font_size * factor,
        renderer_core::LineHeight::Natural => natural(style),
    }
}

/// What `line-height: normal` comes to for this face at this size — the font's own ascent and descent, which is what the browser will lay the line out with.
///
/// Guessing it as a multiple of the size is close and wrong, and wrong by a pixel a row accumulates: a list of twenty items ended forty pixels below where hit-testing believed it was.
fn natural(style: &TextStyle) -> f32 {
    let settings = if needs_probe(style) {
        probe_settings(style)
    } else {
        String::new()
    };
    let font = font_of(style);
    let key = format!("{font};{settings}");
    if let Some(known) = LINE_BOXES.with(|cache| cache.borrow().get(&key).copied()) {
        return known;
    }
    let measured = laid_out(&font, &settings, "Hg")
        .map(|(_, height)| height)
        .filter(|height| *height > 0.0)
        // A page that will not lay out a probe still has to be measured for, and this is what most faces come to.
        .unwrap_or(style.font_size * 1.2);
    LINE_BOXES.with(|cache| cache.borrow_mut().insert(key, measured));
    measured
}

/// How far below the top of its line box a line in `style` sits on its baseline: half the leading the line box adds, then the face's ascent, as a document lays a line out.
pub(crate) fn baseline(style: &TextStyle) -> f32 {
    let (ascent, descent) = content_area(style);
    (line_height(style) - (ascent + descent)) / 2.0 + ascent
}

/// How far the face's content area reaches above and below the baseline in `style`: its ascent and descent, which a document centers in the line box.
fn content_area(style: &TextStyle) -> (f32, f32) {
    with_context(|ctx| {
        let (font, scale) = canvas_font(style);
        ctx.set_font(&font);
        ctx.measure_text("Hg")
            .map(|m| {
                (
                    m.font_bounding_box_ascent() as f32 * scale,
                    m.font_bounding_box_descent() as f32 * scale,
                )
            })
            .unwrap_or((style.font_size * 0.8, style.font_size * 0.2))
    })
    .unwrap_or((style.font_size * 0.8, style.font_size * 0.2))
}

/// A paragraph as the browser lays it out: its text in the case its style shows it in, every ruby base glued into one word as `white-space: nowrap` keeps its `<ruby>` on one line, and what each base and each box set among its words adds to its line.
struct Shown<'a> {
    cased: renderer_core::CasedText<'a>,
    bases: Vec<Base>,
    boxes: Vec<Held>,
}

/// One box set among a paragraph's words, as the browser sets an inline block on its line's baseline: where its stand-in is in the shown text, how much wider than the stand-in it is, and how far it reaches past the line box above and below.
struct Held {
    range: std::ops::Range<usize>,
    held: renderer_core::InlineBox,
    widening: f32,
    above: f32,
    below: f32,
}

/// One ruby base of a paragraph: where it is in the shown text, how much wider its reading makes it, and how much taller it makes its line.
struct Base {
    range: std::ops::Range<usize>,
    widening: f32,
    room: f32,
}

impl<'a> Shown<'a> {
    fn of(text: &'a str, spans: Option<&'a [Span]>, style: &TextStyle) -> Self {
        let cased = case_text(text, spans, style).glued();
        let bases = cased
            .spans
            .iter()
            .flat_map(|spans| spans.iter())
            .filter_map(|span| {
                let reading = span.ruby.as_deref()?;
                let range = span.range.start as usize..span.range.end as usize;
                let run_style = span.over.over(style, geometry_core::Size::ZERO);
                let fit = crate::runs::fit_reading(
                    cased.text.get(range.clone())?,
                    reading,
                    &run_style,
                    &mut width_of,
                );
                Some(Base {
                    range,
                    widening: fit.widening,
                    room: reading_room(&run_style),
                })
            })
            .collect();
        let line = line_height(style);
        let on = baseline(style);
        let boxes = cased
            .spans
            .iter()
            .flat_map(|spans| spans.iter())
            .filter_map(|span| {
                let held = span.inline?;
                let range = span.range.start as usize..span.range.end as usize;
                let stand_in = width_of(cased.text.get(range.clone())?, style);
                Some(Held {
                    range,
                    held,
                    widening: held.width - stand_in,
                    above: (held.ascent() - on).max(0.0),
                    below: (held.descent() - (line - on)).max(0.0),
                })
            })
            .collect();
        Self {
            cased,
            bases,
            boxes,
        }
    }

    fn text(&self) -> &str {
        &self.cased.text
    }

    /// The bases that begin inside `run`, a slice of the shown text.
    fn bases_in(&self, run: &str) -> impl Iterator<Item = &Base> {
        let start = run.as_ptr() as usize - self.text().as_ptr() as usize;
        let span = start..start + run.len();
        self.bases
            .iter()
            .filter(move |base| span.contains(&base.range.start))
    }

    /// The boxes whose stand-ins are inside `run`, a slice of the shown text, each with where in `run` it stands.
    fn boxes_in<'s>(&'s self, run: &str) -> impl Iterator<Item = (usize, usize, &'s Held)> + 's {
        let start = run.as_ptr() as usize - self.text().as_ptr() as usize;
        let span = start..start + run.len();
        self.boxes
            .iter()
            .enumerate()
            .filter(move |(_, held)| span.contains(&held.range.start))
            .map(move |(index, held)| (index, held.range.start - start, held))
    }

    /// How wide `run`, a slice of the shown text, comes out: its letters, the room the readings of the bases in it widen them by, and the room its boxes take past their stand-ins.
    fn width(&self, run: &str, style: &TextStyle) -> f32 {
        width_of(run, style)
            + self.bases_in(run).map(|base| base.widening).sum::<f32>()
            + self
                .boxes_in(run)
                .map(|(_, _, held)| held.widening)
                .sum::<f32>()
    }

    /// How much higher than its line box `line`, a slice of the shown text, reaches to hold the readings over it and the boxes on it.
    fn above(&self, line: &str) -> f32 {
        self.bases_in(line)
            .map(|base| base.room)
            .chain(self.boxes_in(line).map(|(_, _, held)| held.above))
            .fold(0.0, f32::max)
    }

    /// How much lower than its line box `line`, a slice of the shown text, reaches to hold the boxes on it.
    fn below(&self, line: &str) -> f32 {
        self.boxes_in(line)
            .map(|(_, _, held)| held.below)
            .fold(0.0, f32::max)
    }

    /// How much taller than a line box `line`, a slice of the shown text, comes out to hold the readings over it and the boxes on it.
    fn room(&self, line: &str) -> f32 {
        self.above(line) + self.below(line)
    }
}

/// How much a reading over a base in `style` makes its line grow: its `<rt>`, one line box as tall as its size, sits on the face's content area, and what of it the half-leading above cannot hold the browser adds to the line.
fn reading_room(style: &TextStyle) -> f32 {
    let (ascent, descent) = content_area(style);
    let half_leading = (line_height(style) - (ascent + descent)) / 2.0;
    (style.ruby.nominal(style.font_size) - half_leading).max(0.0)
}

/// The paragraph as the browser would break it, in the style it will be drawn in: its widest line and how tall its lines come out, the room their readings take included.
fn wrap(shown: &Shown<'_>, max_width: f32, style: &TextStyle) -> (f32, f32) {
    let text = shown.text();
    let width = |run: &str| shown.width(run, style);
    // `pre` does not hang a space at the end of a line the way `pre-wrap` does: there it takes its room, and a caret after it is drawn after it.
    let (widest, mut lines) = match style.text_wrap {
        TextWrap::NoWrap => crate::wrap::unbroken(text, width),
        TextWrap::Wrap => crate::wrap::greedy(text, column(max_width, style), width),
    };
    if let Some(max) = style.clamp.map(|clamp| clamp.max_lines()) {
        lines = lines.min(max);
    }
    let lines = lines.max(1);
    let mut room = 0.0;
    if !shown.bases.is_empty() || !shown.boxes.is_empty() {
        let mut each = |line: &str| room += shown.room(line);
        match style.text_wrap {
            TextWrap::NoWrap => text.split('\n').take(lines).for_each(each),
            TextWrap::Wrap => {
                let mut seen = 0;
                crate::wrap::each_line(text, column(max_width, style), width, |line| {
                    if seen < lines {
                        each(line);
                    }
                    seen += 1;
                });
            }
        }
    }
    (widest, lines as f32 * line_height(style) + room)
}

/// The width a paragraph in `style` wraps at, given `max_width`.
fn column(max_width: f32, style: &TextStyle) -> f32 {
    // Text that must stay on one line, and a column nothing could overflow, are the same instruction to a wrap.
    if style.text_wrap == TextWrap::NoWrap || !max_width.is_finite() || max_width >= 1.0e5 {
        f32::INFINITY
    } else {
        max_width
    }
}

/// Where the glyphs of the paragraph are drawn, as `(ink_top, ink_height)` from the top of its first line box: each line's ink measured on its baseline, the lines a clamp hides left out. `(0, 0)` for a paragraph that draws nothing.
fn ink(text: &str, max_width: f32, style: &TextStyle) -> (f32, f32) {
    let line = line_height(style);
    let baseline = baseline(style);
    let shown = style.clamp.map_or(usize::MAX, |clamp| clamp.max_lines());
    let mut index = 0usize;
    let mut extent: Option<(f32, f32)> = None;
    crate::wrap::each_line(
        text,
        column(max_width, style),
        |run| width_of(run, style),
        |run| {
            if index < shown
                && let Some((ascent, descent)) = ink_of(run, style)
            {
                let on = index as f32 * line + baseline;
                extent = Some(match extent {
                    Some((top, bottom)) => (top.min(on - ascent), bottom.max(on + descent)),
                    None => (on - ascent, on + descent),
                });
            }
            index += 1;
        },
    );
    extent.map_or((0.0, 0.0), |(top, bottom)| (top, bottom - top))
}

/// How far the glyphs of one line reach above and below its baseline, or `None` for a line that draws none.
fn ink_of(run: &str, style: &TextStyle) -> Option<(f32, f32)> {
    if run.trim().is_empty() {
        return None;
    }
    with_context(|ctx| {
        let (font, scale) = canvas_font(style);
        ctx.set_font(&font);
        ctx.measure_text(run).ok().map(|m| {
            (
                m.actual_bounding_box_ascent() as f32 * scale,
                m.actual_bounding_box_descent() as f32 * scale,
            )
        })
    })
    .flatten()
    .filter(|(ascent, descent)| ascent + descent > 0.0)
}

/// How wide and tall `text` comes out on one line when the browser lays it out in `font` and `settings`, asked of the browser.
///
/// Measures a line box too: a canvas reports the *font's* box, and `line-height: normal` is not quite that — the difference is under a pixel and a column of twenty rows is twenty of them. So the question is put to the thing that will answer it later anyway: a box with this font and one line in it, measured and thrown away. It costs a layout, which is why the answer is kept: a face at a size has one line height and nothing a paragraph does changes it.
fn laid_out(font: &str, settings: &str, text: &str) -> Option<(f32, f32)> {
    let document = web_sys::window()?.document()?;
    let body = document.body()?;
    let probe = document
        .create_element("div")
        .ok()?
        .dyn_into::<web_sys::HtmlElement>()
        .ok()?;
    probe
        .set_attribute(
            "style",
            &format!(
                "position:absolute;top:-9999px;left:-9999px;visibility:hidden;white-space:pre;font:{font};{NO_MADE_UP_BOLD};{settings}"
            ),
        )
        .ok()?;
    probe.set_text_content(Some(text));
    body.append_child(probe.as_ref()).ok()?;
    let rect = probe.get_bounding_client_rect();
    probe.remove();
    Some((rect.width() as f32, rect.height() as f32))
}

/// Measures with the same engine that will draw.
#[derive(Clone, Copy, Debug, Default)]
pub struct CanvasTextMetrics;

impl TextMetrics for CanvasTextMetrics {
    /// Spans change color and weight within a paragraph. Measuring each separately and summing would be more faithful; measuring the whole run in the paragraph's own style is what the layout above asks for, and the difference only shows where a span changes the weight of a long line.
    fn measure(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> (f32, f32) {
        wrap(&Shown::of(text, spans, style), max_width, style)
    }

    fn min_content(&self, text: &str, spans: Option<&[Span]>, style: &TextStyle) -> (f32, f32) {
        let shown = Shown::of(text, spans, style);
        let widest = crate::wrap::widest_word(shown.text(), |word| shown.width(word, style));
        self.measure(text, spans, widest, style)
    }

    fn ink_bounds(&self, text: &str, max_width: f32, style: &TextStyle) -> (f32, f32) {
        ink(&case_text(text, None, style).text, max_width, style)
    }

    /// The browser's wrap and `text-align` inside the box, each cluster measured as the prefix of its line it ends, so kerning across it counts. Placed in the order written: the measurer has no bidi of its own, so right-to-left runs the browser reorders are not reordered here.
    fn laid_lines(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> Vec<TextLine> {
        let laid = Shown::of(text, spans, style);
        let cased = &laid.cased;
        let shown: &str = &cased.text;
        let mut starts = crate::wrap::line_starts(shown, column(max_width, style), |run| {
            laid.width(run, style)
        });
        if shown.ends_with('\n') {
            starts.push(shown.len());
        }
        // A line runs on to where the next begins or its paragraph ends, so the spaces the wrap trimmed off it are still clusters a caret can stand after.
        let ranges: Vec<_> = starts
            .iter()
            .enumerate()
            .map(|(index, &start)| {
                let paragraph_end = shown[start..]
                    .find('\n')
                    .map_or(shown.len(), |at| start + at);
                let next = starts.get(index + 1).copied().unwrap_or(shown.len());
                start..paragraph_end.min(next)
            })
            .collect();
        let wraps = column(max_width, style).is_finite();
        let slack_in = |line: &str| {
            let room = if max_width.is_finite() && max_width < 1.0e5 {
                max_width
            } else {
                0.0
            };
            let width = match wraps {
                true => laid.width(line.trim_end(), style),
                false => laid.width(line, style),
            };
            (room - width).max(0.0)
        };
        ranges
            .into_iter()
            .map(|range| {
                let line = &shown[range.clone()];
                let start_x = match (style.text_align, style.direction) {
                    (renderer_core::TextAlign::Center, _) => slack_in(line) / 2.0,
                    (renderer_core::TextAlign::End, Direction::Ltr)
                    | (
                        renderer_core::TextAlign::Start | renderer_core::TextAlign::Justify,
                        Direction::Rtl,
                    ) => slack_in(line),
                    (renderer_core::TextAlign::End, Direction::Rtl)
                    | (
                        renderer_core::TextAlign::Start | renderer_core::TextAlign::Justify,
                        Direction::Ltr,
                    ) => 0.0,
                };
                let (mut end, mut before) = (0, 0.0);
                TextLine::left_to_right(cased, text, range, start_x, |part| {
                    end += part.len();
                    let after = width_of(&line[..end], style);
                    let advance = after - before;
                    before = after;
                    advance
                })
            })
            .collect()
    }

    /// The browser's wrap, each line's baseline where its line box, grown by what reaches past it, puts it, and each box from the left edge of its stand-in, ignoring alignment as [`measure`](Self::measure) does.
    fn placement(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> TextPlacement {
        let shown = Shown::of(text, spans, style);
        let line_box = line_height(style);
        let on = baseline(style);
        let mut boxes = vec![None; shown.boxes.len()];
        let mut first = None;
        let mut top = 0.0;
        let mut each = |line: &str| {
            let at = top + shown.above(line) + on;
            first.get_or_insert(at);
            for (index, offset, held) in shown.boxes_in(line) {
                let x = shown.width(&line[..offset], style);
                boxes[index] = Some((x, at - held.held.baseline));
            }
            top = at - on + line_box + shown.below(line);
        };
        match style.text_wrap {
            TextWrap::NoWrap => shown.text().split('\n').for_each(&mut each),
            TextWrap::Wrap => crate::wrap::each_line(
                shown.text(),
                column(max_width, style),
                |run| shown.width(run, style),
                &mut each,
            ),
        }
        TextPlacement {
            baseline: first.unwrap_or(on),
            boxes,
        }
    }

    /// Asked with a size and nothing else, which is the default face at that size.
    fn line_height(&self, font_size: f32) -> f32 {
        natural(&TextStyle::new(font_size, renderer_core::Color::BLACK))
    }

    /// How many batches of faces the page has finished loading since it started listening, see [`remeasure_on_font_load`].
    fn generation(&self) -> u64 {
        FONT_LOADS.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// The faces belong to the page rather than to any one surface on it, so every surface measuring with [`CanvasTextMetrics`] follows the same count.
static FONT_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Measures every text again, once, each time the page finishes loading fonts.
///
/// A face the page declares with `@font-face` arrives after the first layout — nothing waits for it, which is what `font-display: swap` promises — so text was measured in whatever the browser fell back to. The browser re-flows its own boxes when the face lands; Telar's layout, which hit-testing and scrolling read, has to be told. `loadingdone` fires once per batch of faces that finished together, so one batch is one relayout however many faces it held.
pub fn remeasure_on_font_load() {
    reactive_local::dropless_thread_local! {
        static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if LISTENING.with(|listening| listening.replace(true)) {
        return;
    }
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let on_loaded =
        wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(|_: web_sys::Event| {
            fonts_loaded()
        });
    let _ = document
        .fonts()
        .add_event_listener_with_callback("loadingdone", on_loaded.as_ref().unchecked_ref());
    // Listening for the life of the page, which is the life of the app.
    on_loaded.forget();
}

fn fonts_loaded() {
    LINE_BOXES.with(|cache| cache.borrow_mut().clear());
    PROBED.with(|cache| cache.borrow_mut().clear());
    FONT_LOADS.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    if let Some(wake) = platform_core::loop_waker() {
        wake();
    }
}
