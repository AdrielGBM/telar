//! [`TextDecoration`]: the lines drawn along the glyphs, under them and through them, placed and sized from the font's own metrics unless the style says otherwise.

use geometry_core::Size;

use super::{Paint, TextLength};

/// How a decoration's lines are drawn: straight, or as a wave, the mark a checker leaves under what it says is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DecorationStyle {
    /// A straight line.
    #[default]
    Solid,
    /// A wave, which swings [`WAVY_UNDERLINE_DEPTH`] line thicknesses below where a straight line lies.
    Wavy,
}

/// How far a wavy underline swings below where a straight one lies, in thicknesses of its line: what every backend draws and what bounds its ink.
pub const WAVY_UNDERLINE_DEPTH: f32 = 2.0;

/// How far below the baseline an underline starts, or how thick it is: the face's own metric, or a length the style names.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum DecorationMetric {
    /// The face's own metric.
    #[default]
    FromFont,
    /// A length in pixels.
    Px(f32),
}

impl DecorationMetric {
    /// The metric in pixels, `from_font` standing in for the face's own.
    pub fn or_font(self, from_font: f32) -> f32 {
        match self {
            DecorationMetric::FromFont => from_font,
            DecorationMetric::Px(px) => px,
        }
    }
}

/// A [`DecorationMetric`] as a declaration writes it, with an `em` or a fraction of the surface still to resolve.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum DecorationLength {
    /// The face's own metric.
    #[default]
    FromFont,
    /// A length still to resolve.
    Length(TextLength),
}

impl DecorationLength {
    /// The metric this comes to, with `em` taken against `em_base` and a fraction of the surface against `surface`.
    pub fn resolve(self, em_base: f32, surface: Size) -> DecorationMetric {
        match self {
            DecorationLength::FromFont => DecorationMetric::FromFont,
            DecorationLength::Length(length) => {
                DecorationMetric::Px(length.resolve(em_base, surface))
            }
        }
    }

    /// Whether resolving this reads the surface's size.
    pub fn is_surface_relative(self) -> bool {
        matches!(self, DecorationLength::Length(length) if length.is_surface_relative())
    }

    /// The same length with a fraction of the surface turned into the pixels it comes to on `surface`.
    pub fn on_surface(self, surface: Size) -> Self {
        match self {
            DecorationLength::Length(length) => {
                DecorationLength::Length(length.on_surface(surface))
            }
            from_font => from_font,
        }
    }
}

impl<T: Into<TextLength>> From<T> for DecorationLength {
    fn from(length: T) -> Self {
        DecorationLength::Length(length.into())
    }
}

/// The lines drawn along a run of text, as CSS's `text-decoration` longhands describe them: one under the glyphs, one through them or both, straight or wavy, how far below the baseline the underline's top edge sits (`text-underline-offset`), how thick the lines are and in what paint, the text's own when `color` is `None`. Both lines share the style, the thickness and the paint, as a document draws them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextDecoration {
    /// Whether a line is drawn under the glyphs.
    pub underline: bool,
    /// Whether a line is drawn through the glyphs, where the face says a strike-through lies.
    pub strikethrough: bool,
    /// Whether the lines are straight or wavy.
    pub style: DecorationStyle,
    /// How far below the baseline the underline's top edge sits.
    pub offset: DecorationMetric,
    /// How thick the lines are.
    pub thickness: DecorationMetric,
    /// The paint of the lines, or `None` for the text's own.
    pub color: Option<Paint>,
}

impl TextDecoration {
    /// Whether a line is drawn at all.
    pub fn is_drawn(&self) -> bool {
        self.underline || self.strikethrough
    }

    /// Sets whether the lines are straight or wavy.
    pub fn with_style(mut self, style: DecorationStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets how far below the baseline the underline's top edge sits, in pixels.
    pub fn with_offset(mut self, px: f32) -> Self {
        self.offset = DecorationMetric::Px(px);
        self
    }

    /// Sets the lines' thickness in pixels.
    pub fn with_thickness(mut self, px: f32) -> Self {
        self.thickness = DecorationMetric::Px(px);
        self
    }

    /// Paints the lines in `color` instead of the text's own.
    pub fn with_color(mut self, color: impl Into<Paint>) -> Self {
        self.color = Some(color.into());
        self
    }
}
