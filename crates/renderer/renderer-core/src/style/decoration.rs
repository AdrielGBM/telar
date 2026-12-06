//! [`TextDecoration`]: a line drawn along the glyphs, placed and sized from the font's own metrics unless the style says otherwise.

use geometry_core::Size;

use super::{Paint, TextLength};

/// Which line a decoration draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DecorationLine {
    /// No line.
    #[default]
    None,
    /// A line under the glyphs.
    Underline,
}

/// How a decoration's line is drawn: straight, or as a wave, the mark a checker leaves under what it says is wrong.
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

/// The line drawn along a run of text, as CSS's `text-decoration` longhands describe one: which line, straight or wavy, how far below the baseline its top edge sits (`text-underline-offset`), how thick it is and in what paint, the text's own when `color` is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextDecoration {
    /// Which line is drawn.
    pub line: DecorationLine,
    /// Whether the line is straight or wavy.
    pub style: DecorationStyle,
    /// How far below the baseline the line's top edge sits.
    pub offset: DecorationMetric,
    /// How thick the line is.
    pub thickness: DecorationMetric,
    /// The paint of the line, or `None` for the text's own.
    pub color: Option<Paint>,
}

impl TextDecoration {
    /// An underline with every other property at its default.
    pub fn underline() -> Self {
        Self {
            line: DecorationLine::Underline,
            ..Self::default()
        }
    }

    /// Whether a line is drawn at all.
    pub fn is_drawn(&self) -> bool {
        self.line != DecorationLine::None
    }

    /// Sets whether the line is straight or wavy.
    pub fn with_style(mut self, style: DecorationStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets how far below the baseline the line's top edge sits, in pixels.
    pub fn with_offset(mut self, px: f32) -> Self {
        self.offset = DecorationMetric::Px(px);
        self
    }

    /// Sets the line's thickness in pixels.
    pub fn with_thickness(mut self, px: f32) -> Self {
        self.thickness = DecorationMetric::Px(px);
        self
    }

    /// Paints the line in `color` instead of the text's own.
    pub fn with_color(mut self, color: impl Into<Paint>) -> Self {
        self.color = Some(color.into());
        self
    }
}
