//! Shaping a string into positioned glyphs, and rasterizing the ones the atlas does not hold.

use super::TextShaper;
use super::cache::{
    Placed, Shaped, ShapingCacheKey, hash_spans, hash_text, line_snapped_height, text_style_bits,
    visible_lines,
};
use super::ruby::{Laid, Lift};
use super::{
    effective_line_height, from_cosmic_color, glyph_index_at, in_layout_units, line_offsets,
    make_buffer, make_cased_buffer, physical_glyph, resolve_coverage, shape_buffer, shown,
};
use cosmic_text::{CacheKey, SwashContent, Wrap};
use geometry_core::{Color, Rect};
use renderer_core::{
    PlacedGlyph, Raster, Span, TextAlign, TextLine, TextPlacement, TextStyle, TextWrap,
};

use super::atlas::{AtlasEntry, GlyphInfo};

impl TextShaper {
    /// How each line of `laid` moves to give its readings room, with its baseline shifted as `style` draws it; empty for a paragraph without readings, whose lines stay where cosmic-text put them.
    pub(super) fn lifts(&mut self, laid: &Laid, style: &TextStyle) -> Vec<Lift> {
        if laid.readings.is_empty() && laid.boxes.is_empty() {
            return Vec::new();
        }
        laid.lifts(self.baseline_shift(style) as f32)
    }
}

impl TextShaper {
    /// Lays `text` into `rect`, `spans` coloring and restyling the byte ranges that differ from `style`.
    pub fn layout_glyphs(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        rect: Rect,
        style: &TextStyle,
        scale_factor: f32,
        out: &mut Vec<GlyphInfo>,
    ) {
        out.clear();
        let Some(shaped) = self.shaped(text, spans, rect, style, scale_factor) else {
            return;
        };
        let ink = style.color.solid_color();
        let (origin_x, origin_y) = glyph_origin(rect, scale_factor, style.raster);
        out.reserve(shaped.glyphs.len());
        for glyph in shaped.glyphs.iter() {
            let color = glyph.color.unwrap_or(ink);
            let Some(entry) = self.packed(glyph.cache_key, style, scale_factor, color) else {
                continue;
            };
            // Physical pixels, so divide by the scale factor for the logical coordinates the viewport shader expects.
            let screen_x = (origin_x + (glyph.x + entry.placement_left) as f32) / scale_factor;
            let screen_y = (origin_y + (glyph.y - entry.placement_top) as f32) / scale_factor;
            out.push(GlyphInfo {
                dest_rect: [
                    screen_x,
                    screen_y,
                    entry.glyph_width as f32 / scale_factor,
                    entry.glyph_height as f32 / scale_factor,
                ],
                uv_min: entry.uv_min,
                uv_max: entry.uv_max,
                color: match entry.is_color_glyph {
                    true => [1.0; 4],
                    false => color.to_array(),
                },
            });
        }
    }

    /// What the glyphs [`layout_glyphs`](Self::layout_glyphs) lays into `rect` cover, with the room each advances over, which a line drawn along them runs across. It reaches past `rect` where the text does: a word or a line that never breaks in a box too narrow for it, a letter that leans out of its own room. `None` when there are none.
    pub fn covered(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        rect: Rect,
        style: &TextStyle,
        scale_factor: f32,
    ) -> Option<Rect> {
        let shaped = self.shaped(text, spans, rect, style, scale_factor)?;
        let [left, top, right, bottom] = shaped.covered?.map(|at| at as f32);
        let (origin_x, origin_y) = glyph_origin(rect, scale_factor, style.raster);
        Some(Rect::new(
            (origin_x + left) / scale_factor,
            (origin_y + top) / scale_factor,
            (right - left) / scale_factor,
            (bottom - top) / scale_factor,
        ))
    }

    fn shaped(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        rect: Rect,
        style: &TextStyle,
        scale_factor: f32,
    ) -> Option<Shaped> {
        self.sync_fonts();
        if rect.width.ceil() as u32 == 0 || rect.height.ceil() as u32 == 0 || text.is_empty() {
            return None;
        }
        let spans = spans.filter(|spans| !spans.is_empty());
        let visible_lines = visible_lines(rect.height, style);
        let key = ShapingCacheKey {
            text_hash: hash_text(text),
            font_size_bits: style.font_size.to_bits(),
            width_bits: rect.width.to_bits(),
            visible_lines,
            scale_factor_bits: scale_factor.to_bits(),
            style_bits: text_style_bits(style),
            spans: spans.map(|spans| hash_spans(spans, style, rect.height)),
        };
        if let Some(cached) = self.shaping_cache.get(&key) {
            return Some(cached.clone());
        }
        // A run may set lines of its own height, so how many a box holds is only known of a paragraph in one style.
        let height = match spans {
            Some(_) => rect.height,
            None => line_snapped_height(visible_lines, style),
        };
        let laid = make_buffer(
            &mut self.font_system,
            &mut self.matcher,
            text,
            spans,
            Rect { height, ..rect },
            style,
        );
        let shift = self.baseline_shift(style) as f32;
        let placed: Vec<(Placed, [i32; 2])> = laid
            .placed_glyphs(shift)
            .iter()
            .map(|(glyph, baseline)| {
                // cosmic-text's `physical` adds the offset without scaling it, so the baseline must be pre-scaled here or every line packs onto the first at high DPI.
                let physical = physical_glyph(
                    glyph,
                    (0., baseline * scale_factor),
                    scale_factor,
                    style.raster,
                );
                let advanced_over = [
                    (glyph.x * scale_factor).floor() as i32,
                    ((glyph.x + glyph.w) * scale_factor).ceil() as i32,
                ];
                let placed = Placed {
                    cache_key: physical.cache_key,
                    x: physical.x,
                    y: physical.y,
                    color: glyph.color_opt.map(from_cosmic_color),
                };
                (placed, advanced_over)
            })
            .collect();
        drop(laid);
        let ink = style.color.solid_color();
        let mut covered: Option<[i32; 4]> = None;
        for (glyph, [from, to]) in &placed {
            let color = glyph.color.unwrap_or(ink);
            let mut area = [*from, glyph.y, *to, glyph.y];
            if let Some(entry) = self.packed(glyph.cache_key, style, scale_factor, color) {
                let (left, top) = (
                    glyph.x + entry.placement_left,
                    glyph.y - entry.placement_top,
                );
                area = around(
                    area,
                    [
                        left,
                        top,
                        left + entry.glyph_width as i32,
                        top + entry.glyph_height as i32,
                    ],
                );
            }
            covered = Some(covered.map_or(area, |covered| around(covered, area)));
        }
        let shaped = Shaped {
            glyphs: placed.into_iter().map(|(glyph, _)| glyph).collect(),
            covered,
        };
        self.shaping_cache.insert(key, shaped.clone());
        Some(shaped)
    }

    /// Where the atlas holds a glyph, rasterized into it on a miss, or `None` for one with nothing to draw. The atlas stores mask glyphs white and the tint is applied by whoever draws them, which lets a paragraph color each run differently while sharing one glyph cache.
    fn packed(
        &mut self,
        cache_key: CacheKey,
        style: &TextStyle,
        scale_factor: f32,
        color: Color,
    ) -> Option<AtlasEntry> {
        if let Some(entry) = self.atlas.fetch(&cache_key) {
            return Some(entry);
        }
        if self.blank_glyphs.contains(&cache_key) {
            return None;
        }
        // swash returns a usable bitmap for normal and color glyphs; for COLR v1 it returns `None` or an empty placement, and skrifa rasterizes instead.
        let raster: Option<(u32, u32, i32, i32, Vec<u8>, bool)> = {
            let img_opt = self.swash_cache.get_image(&mut self.font_system, cache_key);
            match img_opt {
                Some(img) if img.placement.width != 0 && img.placement.height != 0 => {
                    let w = img.placement.width;
                    let h = img.placement.height;
                    let pl = img.placement.left;
                    let pt = img.placement.top;
                    let (pixels, is_color_glyph) = match img.content {
                        SwashContent::Mask => {
                            let mut out = vec![0u8; (w * h * 4) as usize];
                            for (i, &mask) in img.data.iter().enumerate() {
                                out[i * 4] = 255;
                                out[i * 4 + 1] = 255;
                                out[i * 4 + 2] = 255;
                                out[i * 4 + 3] = resolve_coverage(mask, style.raster);
                            }
                            (out, false)
                        }
                        SwashContent::SubpixelMask => {
                            let mut out = vec![0u8; (w * h * 4) as usize];
                            for (i, chunk) in img.data.as_chunks::<3>().0.iter().enumerate() {
                                // Known limitation: subpixel AA needs per-channel alpha compositing in the renderer to preserve the per-color masks. Averaging RGB to grayscale loses that, which reads worse on LCD screens.
                                let mask = ((chunk[0] as u32 + chunk[1] as u32 + chunk[2] as u32)
                                    / 3) as u8;
                                out[i * 4] = 255;
                                out[i * 4 + 1] = 255;
                                out[i * 4 + 2] = 255;
                                out[i * 4 + 3] = resolve_coverage(mask, style.raster);
                            }
                            (out, false)
                        }
                        SwashContent::Color => (img.data.to_vec(), true),
                    };
                    Some((w, h, pl, pt, pixels, is_color_glyph))
                }
                _ => None,
            }
        };

        let (w, h, pl, pt, pixels, is_color_glyph) = match raster {
            Some(r) => r,
            None => match self.rasterize_colr_atlas_glyph(
                cache_key,
                style.font_size * scale_factor,
                color.to_rgba8(),
            ) {
                Some(r) => r,
                None => {
                    self.blank_glyphs.insert(cache_key);
                    return None;
                }
            },
        };

        loop {
            let packed = self
                .atlas
                .insert(cache_key, &pixels, w, h, pl, pt, is_color_glyph);
            if packed.is_some() {
                return packed;
            }
            let evicted = self.atlas.evict_lru()?;
            self.swash_cache.image_cache.remove(&evicted);
        }
    }

    /// The `(width, height)` `text` takes when wrapped to `max_width`, in logical pixels; `(0.0, 0.0)` for empty text or a wrapping style given no width.
    pub fn measure_text(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> (f32, f32) {
        self.sync_fonts();
        if text.is_empty() {
            return (0.0, 0.0);
        }

        // A no-wrap style has no wrap width to be zero: it measures its natural width whatever box it was offered, which is the whole point of asking for one line.
        let width_u32 = max_width.ceil() as u32;
        if width_u32 == 0 && style.text_wrap == TextWrap::Wrap {
            return (0.0, 0.0);
        }

        // Uncached: the key is the paragraph's own style, which two paragraphs differing only in spans would share.
        let spans = spans.filter(|s| !s.is_empty());
        let cache_key = (
            hash_text(text),
            max_width.to_bits(),
            style.font_size.to_bits(),
            text_style_bits(style),
        );
        if spans.is_none()
            && let Some(&cached) = self.measure_cache.get(&cache_key)
        {
            return cached;
        }

        // A line that never breaks takes its whole width whatever box it is offered, as a document measures one, though it is drawn cut short in a box too narrow for it.
        let width = match style.text_wrap {
            TextWrap::NoWrap => f32::INFINITY,
            TextWrap::Wrap => max_width,
        };
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width,
            height: 100000.0,
        };
        // `make_buffer` already applies the clamp, so the measured extent reflects it.
        let laid = make_buffer(
            &mut self.font_system,
            &mut self.matcher,
            text,
            spans,
            rect,
            style,
        );
        let lifts = self.lifts(&laid, style);

        let mut width: f32 = 0.0;
        let mut height: f32 = 0.0;
        let line_height = effective_line_height(style);

        for (line, run) in laid.buffer.layout_runs().enumerate() {
            let (drop, below) = lifts
                .get(line)
                .map_or((0.0, 0.0), |lift| (lift.drop, lift.below));
            // From the line's top, not its baseline: `line_y` is where the letters sit, so adding a line height to it counted the ascent twice and every text box reserved nearly half again what it draws.
            height = run.line_top + drop + line_height + below;
            // The line's advance width, not the glyph ink boxes: the last glyph's advance extends past its ink, so an ink-based width leaves the box a hair too narrow and the renderer wraps the final glyph.
            width = width.max(run.line_w);
        }

        let result = (in_layout_units(width), height);
        if spans.is_none() {
            self.measure_cache.insert(cache_key, result);
        }
        result
    }

    /// The narrowest `(width, height)` `text` lays out in without breaking inside a word: the widest run between the break opportunities cosmic-text finds (UAX #14, so between CJK ideographs too), and the height [`measure_text`](Self::measure_text) gives at that width, which is the width a box sized by this answer is drawn at.
    /// The byte of the glyph under `at` in `text` laid out at `max_width`, as [`measure_text`](Self::measure_text) lays it out. `None` between lines and past their ends.
    pub fn index_at(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
        at: (f32, f32),
    ) -> Option<usize> {
        self.sync_fonts();
        if text.is_empty() {
            return None;
        }
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: max_width,
            height: 100000.0,
        };
        let cased = shown(&mut self.font_system, &mut self.matcher, text, spans, style);
        let laid = make_cased_buffer(
            &mut self.font_system,
            &mut self.matcher,
            &cased.text,
            cased.spans.as_deref(),
            rect,
            style,
        );
        let lifts = self.lifts(&laid, style);
        glyph_index_at(&laid, &lifts, effective_line_height(style), at)
            .map(|shown| cased.source_index(shown))
    }

    /// Where `text` laid out at `max_width` as [`measure_text`](Self::measure_text) lays it out has its first baseline, and where each box its spans set among its words stands. See [`renderer_core::TextMetrics::placement`].
    pub fn placement(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> TextPlacement {
        self.sync_fonts();
        let spans = spans.filter(|spans| !spans.is_empty());
        let held = spans.map_or(0, |spans| renderer_core::inline_boxes(spans).count());
        if text.is_empty() {
            return TextPlacement {
                baseline: 0.0,
                boxes: vec![None; held],
            };
        }
        let key = (
            hash_text(text),
            max_width.to_bits(),
            style.font_size.to_bits(),
            text_style_bits(style),
        );
        if spans.is_none()
            && let Some(&baseline) = self.placement_cache.get(&key)
        {
            return TextPlacement {
                baseline,
                boxes: Vec::new(),
            };
        }
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: max_width,
            height: 100000.0,
        };
        let laid = make_buffer(
            &mut self.font_system,
            &mut self.matcher,
            text,
            spans,
            rect,
            style,
        );
        let shift = self.baseline_shift(style) as f32;
        let placement = TextPlacement {
            baseline: laid.first_baseline(shift),
            boxes: laid.placed_boxes(shift, held),
        };
        if spans.is_none() {
            self.placement_cache.insert(key, placement.baseline);
        }
        placement
    }

    /// The visual lines of `text` laid out at `max_width` as [`layout_glyphs`](Self::layout_glyphs) draws them, before any clamp, cut into grapheme clusters in the bytes it was written in. See [`renderer_core::TextMetrics::laid_lines`].
    pub fn laid_lines(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        max_width: f32,
        style: &TextStyle,
    ) -> Vec<TextLine> {
        self.sync_fonts();
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: max_width,
            height: 100000.0,
        };
        let cased = shown(&mut self.font_system, &mut self.matcher, text, spans, style);
        let buffer = shape_buffer(
            &mut self.font_system,
            &mut self.matcher,
            &cased.text,
            cased.spans.as_deref(),
            rect,
            style,
        )
        .buffer;
        let offsets = line_offsets(&buffer);
        let mut lines: Vec<TextLine> = buffer
            .layout_runs()
            .map(|run| {
                let offset = offsets[run.line_i];
                let glyphs: Vec<PlacedGlyph> = run
                    .glyphs
                    .iter()
                    .map(|glyph| PlacedGlyph {
                        bytes: offset + glyph.start..offset + glyph.end,
                        x: glyph.x,
                        width: glyph.w,
                        level: glyph.level.number(),
                    })
                    .collect();
                let shown = match (
                    glyphs.iter().map(|g| g.bytes.start).min(),
                    glyphs.iter().map(|g| g.bytes.end).max(),
                ) {
                    (Some(start), Some(end)) => start..end,
                    _ => offset..offset,
                };
                let start_x = match run.rtl {
                    true => glyphs.iter().map(|g| g.x + g.width).reduce(f32::max),
                    false => glyphs.iter().map(|g| g.x).reduce(f32::min),
                }
                .unwrap_or_else(|| empty_line_x(style.text_align, run.rtl, max_width));
                TextLine::from_glyphs(&cased, text, shown, run.rtl, start_x, glyphs)
            })
            .collect();
        if lines.is_empty() {
            lines.push(TextLine {
                range: 0..0,
                rtl: false,
                start_x: empty_line_x(style.text_align, false, max_width),
                clusters: Vec::new(),
            });
        }
        lines
    }

    /// The `(width, height)` `text` takes at its narrowest, where a wrapping style breaks at every opportunity; a no-wrap style measures as one line.
    pub fn measure_min_content(
        &mut self,
        text: &str,
        spans: Option<&[Span]>,
        style: &TextStyle,
    ) -> (f32, f32) {
        self.sync_fonts();
        if text.is_empty() || style.text_wrap == TextWrap::NoWrap {
            return self.measure_text(text, spans, 0.0, style);
        }
        let spans = spans.filter(|s| !s.is_empty());
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 100000.0,
        };
        let cased = shown(&mut self.font_system, &mut self.matcher, text, spans, style);
        let mut buffer = shape_buffer(
            &mut self.font_system,
            &mut self.matcher,
            &cased.text,
            cased.spans.as_deref(),
            rect,
            style,
        )
        .buffer;
        buffer.set_wrap(Wrap::Word);
        buffer.shape_until_scroll(&mut self.font_system, false);
        let widest = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0_f32, f32::max);
        self.measure_text(text, spans, in_layout_units(widest), style)
    }

    /// The text's ink bounding box measured from the top of a `[0, max_width] × [0, ∞]` layout rect, at scale 1.0: `(ink_top, ink_height)`. Unlike [`measure_text`](Self::measure_text) (which returns the full line-box height) this is the actual drawn glyph extent, so a caller can *optically* center text — the font's line box reserves ascent room for accents/descenders that short runs like "72%" leave empty, which makes line-box-centered text sit visibly high next to an icon. Empty text or a run with no inked glyphs returns `(0.0, 0.0)`.
    pub fn measure_ink_bounds(
        &mut self,
        text: &str,
        max_width: f32,
        style: &TextStyle,
    ) -> (f32, f32) {
        self.sync_fonts();
        if text.is_empty() || max_width.ceil() as u32 == 0 {
            return (0.0, 0.0);
        }
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: max_width,
            height: 100000.0,
        };
        let buffer = make_buffer(
            &mut self.font_system,
            &mut self.matcher,
            text,
            None,
            rect,
            style,
        )
        .buffer;
        let shift = self.baseline_shift(style) as f32;
        // Collected first, so the immutable `layout_runs` borrow ends before the mutable lookups below.
        let mut glyphs: Vec<(CacheKey, i32)> = Vec::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let p = physical_glyph(glyph, (0.0, run.line_y + shift), 1.0, style.raster);
                glyphs.push((p.cache_key, p.y));
            }
        }
        drop(buffer);
        self.ink_extent(glyphs)
            .map_or((0.0, 0.0), |(top, bottom)| (top, bottom - top))
    }

    /// The rows `glyphs` ink, each placed on its baseline row: `(top, bottom)`, or `None` when none of them inks.
    pub(super) fn ink_extent(&mut self, glyphs: Vec<(CacheKey, i32)>) -> Option<(f32, f32)> {
        let mut min_top = f32::INFINITY;
        let mut max_bottom = f32::NEG_INFINITY;
        for (cache_key, baseline_y) in glyphs {
            if let Some(img) = self.swash_cache.get_image(&mut self.font_system, cache_key) {
                if img.placement.width == 0 || img.placement.height == 0 {
                    continue;
                }
                let top = baseline_y as f32 - img.placement.top as f32;
                min_top = min_top.min(top);
                max_bottom = max_bottom.max(top + img.placement.height as f32);
            }
        }
        (min_top.is_finite() && max_bottom > min_top).then_some((min_top, max_bottom))
    }
}

/// The corner of `rect` in physical pixels, where its glyphs are placed from.
fn glyph_origin(rect: Rect, scale_factor: f32, raster: Raster) -> (f32, f32) {
    let corner = (rect.x * scale_factor, rect.y * scale_factor);
    match raster {
        Raster::Smooth => corner,
        // The placement offsets are whole physical pixels but the text box's own origin is not, and the atlas is sampled with a linear filter, so a quad landing half a texel off smears every glyph edge back into the blend the pixel raster exists to remove. Snapped in physical space, the grid the sampler resolves against.
        Raster::Pixel => (corner.0.round(), corner.1.round()),
    }
}

/// The least area holding both, each as left, top, right and bottom.
fn around(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Where a line holding no glyphs starts in a box `width` wide: cosmic-text lays such a line out without placing it, so the alignment it would have is worked out here.
fn empty_line_x(align: TextAlign, rtl: bool, width: f32) -> f32 {
    let width = if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    };
    match (align, rtl) {
        (TextAlign::Center, _) => width / 2.0,
        (TextAlign::End, false) | (TextAlign::Start | TextAlign::Justify, true) => width,
        (TextAlign::End, true) | (TextAlign::Start | TextAlign::Justify, false) => 0.0,
    }
}
