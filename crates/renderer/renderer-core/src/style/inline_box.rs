//! [`InlineBox`]: a box set among the words of a paragraph, which every target lays out as one unit standing on its line's baseline.

/// The character a box set among a paragraph's words stands as in the paragraph's text: one unit no line is broken inside, one character a selection steps over, and the place a reader meets the box at.
pub const OBJECT_REPLACEMENT: char = '\u{FFFC}';

/// A box set among the words of a paragraph, as the span over its [`OBJECT_REPLACEMENT`] carries it: the room its margin box takes and the baseline it stands on its line's by.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InlineBox {
    /// How wide it is.
    pub width: f32,
    /// How tall it is.
    pub height: f32,
    /// How far below its top its baseline is: that of the first line of text inside it, or its bottom edge when it holds none.
    pub baseline: f32,
    /// Whether no line is broken between it and what it touches before it, so it is never the first of a line on its own: the number of a footnote, a mark after a link. Where a space parts the two, the line may still break there.
    pub kept_with_word: bool,
}

impl InlineBox {
    /// A box `width` by `height` whose baseline is `baseline` below its top.
    pub fn new(width: f32, height: f32, baseline: f32) -> Self {
        Self {
            width,
            height,
            baseline,
            kept_with_word: false,
        }
    }

    /// Whether a paragraph saying `text` before the box keeps it on the line those words end on.
    pub fn is_kept_beside(&self, text: &str) -> bool {
        let touches = |last: char| !last.is_whitespace();
        self.kept_with_word && text.chars().next_back().is_some_and(touches)
    }

    /// How far it reaches above the baseline it stands on.
    pub fn ascent(&self) -> f32 {
        self.baseline
    }

    /// How far it reaches below the baseline it stands on.
    pub fn descent(&self) -> f32 {
        (self.height - self.baseline).max(0.0)
    }
}

/// Where each box `spans` set among a paragraph's words is among those spans, in order: what [`TextPlacement::boxes`](crate::TextPlacement::boxes) is counted in.
pub fn inline_boxes(spans: &[super::Span]) -> impl Iterator<Item = (usize, InlineBox)> + '_ {
    spans
        .iter()
        .enumerate()
        .filter_map(|(at, span)| span.inline.map(|held| (at, held)))
}

/// The stretches of `text` between the boxes `spans` set among its words, in order: one more than there are boxes, any of them empty.
pub fn between_boxes<'t>(text: &'t str, spans: &[super::Span]) -> Vec<&'t str> {
    let mut stretches = Vec::new();
    let mut from = 0;
    for span in spans.iter().filter(|span| span.inline.is_some()) {
        stretches.push(text.get(from..span.range.start as usize).unwrap_or(""));
        from = span.range.end as usize;
    }
    stretches.push(text.get(from..).unwrap_or(""));
    stretches
}
