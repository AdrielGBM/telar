//! Boxes set among a paragraph's words: each stands in the paragraph as one [`OBJECT_REPLACEMENT`](renderer_core::OBJECT_REPLACEMENT) spread to the box's width, which is never drawn, and is placed on its line's baseline once the paragraph is laid into lines.

use cosmic_text::{FontSystem, LayoutRun};
use renderer_core::{InlineBox, TextStyle};
use std::sync::Arc;

use super::ruby::one_line;

/// The stand-in of one box set among a paragraph's words.
pub(super) struct Placeholder {
    /// The metadata its glyph carries: its run's place in the paragraph, counted from one.
    pub(super) run: usize,
    pub(super) held: InlineBox,
    /// The tracking, in em of its run's size, that spreads its glyph to the box's width.
    pub(super) spacing: f32,
}

/// The stand-in whose glyph carries `metadata`, or nothing for a run that is no box.
pub(super) fn placeholder_of(boxes: &[Placeholder], metadata: usize) -> Option<&Placeholder> {
    boxes.iter().find(|placeholder| placeholder.run == metadata)
}

/// The stand-in for `held`, a box whose run of the paragraph, `text`, is shaped in `style` and carries `run` as its metadata: tracked so its one glyph advances by the box's width.
pub(super) fn fit_placeholder(
    font_system: &mut FontSystem,
    family_availability: &mut rustc_hash::FxHashMap<Arc<str>, bool>,
    run: usize,
    text: &str,
    style: &TextStyle,
    held: InlineBox,
) -> Placeholder {
    let (_, advance) = one_line(font_system, family_availability, text, style);
    let spacing = match style.font_size > 0.0 {
        true => (held.width - advance) / style.font_size,
        false => 0.0,
    };
    Placeholder { run, held, spacing }
}

/// How far the boxes on `run` reach above its line box and below it, as `(up, down)`, with the line's glyphs on a baseline `shift` below where cosmic-text puts it.
pub(super) fn reach(boxes: &[Placeholder], run: &LayoutRun<'_>, shift: f32) -> (f32, f32) {
    let baseline = run.line_y + shift;
    let bottom = run.line_top + run.line_height;
    boxes
        .iter()
        .filter(|placeholder| {
            run.glyphs
                .iter()
                .any(|glyph| glyph.metadata == placeholder.run)
        })
        .fold((0.0_f32, 0.0_f32), |(up, down), placeholder| {
            let top = baseline - placeholder.held.ascent();
            let under = baseline + placeholder.held.descent();
            (up.max(run.line_top - top), down.max(under - bottom))
        })
}

#[cfg(test)]
#[path = "inline.test.rs"]
mod tests;
