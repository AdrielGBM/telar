//! [`Declared`]: a partial style — every field optional — which is what a node saying "bold from here down" needs, and what a byte range of a paragraph restyles itself with.

use geometry_core::Size;

use crate::Color;

use super::{
    DecorationLength, DecorationStyle, FontFamily, FontFeatures, FontStyle, FontVariations,
    LineHeight, Paint, Raster, TextAlign, TextCase, TextLength, TextShadow, TextStyle, TextWrap,
};

/// What one place says about the text style around it, each field `None` where it says nothing.
///
/// A *partial* style, and the only honest way to express "bold from here to there" or "this subtree is 11px": a whole `TextStyle` cannot, because every field it does not mean to change still holds a value that would overwrite one. Two callers want exactly this and would otherwise invent it twice — a span of a paragraph overriding the paragraph, and (next) a node overriding what it inherits. They are the same operation on the same data, so they are one type: a span is a cascade child whose extent is a byte range instead of a subtree.
///
/// Every field is an `Option` of a type that already carries its own absence where it has one — `LineHeight` rather than `Option<f32>`, `TextShadow` rather than `Option<Shadow>`. Without that the two would nest into an `Option<Option<T>>` whose layers mean entirely different things: "this node says nothing" and "this node says: none".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Declared {
    /// Overrides [`TextStyle::font_family`].
    pub font_family: Option<FontFamily>,
    /// Overrides [`TextStyle::font_size`], as a length still to resolve.
    pub font_size: Option<TextLength>,
    /// Overrides [`TextStyle::color`].
    pub color: Option<Paint>,
    /// Overrides [`TextStyle::font_weight`].
    pub font_weight: Option<u16>,
    /// Overrides [`TextStyle::font_style`].
    pub font_style: Option<FontStyle>,
    /// Overrides [`TextStyle::line_height`].
    pub line_height: Option<LineHeight>,
    /// Overrides [`TextStyle::letter_spacing`], as a length still to resolve.
    pub letter_spacing: Option<TextLength>,
    /// Overrides [`TextStyle::text_align`].
    pub text_align: Option<TextAlign>,
    /// Overrides [`TextStyle::text_wrap`].
    pub text_wrap: Option<TextWrap>,
    /// Overrides [`TextStyle::text_shadow`].
    pub text_shadow: Option<TextShadow>,
    /// Overrides [`TextStyle::raster`].
    pub raster: Option<Raster>,
    /// Overrides [`TextStyle::font_variations`].
    pub font_variations: Option<FontVariations>,
    /// Overrides [`TextStyle::font_features`].
    pub font_features: Option<FontFeatures>,
    /// Overrides [`TextStyle::text_case`].
    pub text_case: Option<TextCase>,
    /// Overrides [`TextDecoration::underline`](super::TextDecoration::underline).
    pub underline: Option<bool>,
    /// Overrides [`TextDecoration::strikethrough`](super::TextDecoration::strikethrough).
    pub strikethrough: Option<bool>,
    /// Overrides [`TextDecoration::style`](super::TextDecoration::style).
    pub decoration_style: Option<DecorationStyle>,
    /// Overrides [`TextDecoration::offset`](super::TextDecoration::offset), as a length still to resolve.
    pub decoration_offset: Option<DecorationLength>,
    /// Overrides [`TextDecoration::thickness`](super::TextDecoration::thickness), as a length still to resolve.
    pub decoration_thickness: Option<DecorationLength>,
    /// Overrides [`TextDecoration::color`](super::TextDecoration::color).
    pub decoration_color: Option<Paint>,
}

impl Declared {
    /// This declaration with its size settled in pixels against `em_base` and `surface`, for one applied over a style whose own size is not the one its `em` means.
    pub fn sized_against(&self, em_base: f32, surface: Size) -> Self {
        Self {
            font_size: self
                .font_size
                .map(|size| TextLength::Px(size.resolve(em_base, surface))),
            ..self.clone()
        }
    }

    /// `base` with everything this declares applied over it, on a surface of `surface`: a size in `em` is of `base`'s, a spacing in `em` of the size this resolves to, and a fraction of the surface of `surface`.
    ///
    /// A renderer is handed spans already resolved against their surface (see [`on_surface`](Self::on_surface)), so it passes `Size::ZERO`: pixels and `em` are all it can meet.
    pub fn over(&self, base: &TextStyle, surface: Size) -> TextStyle {
        let mut out = base.clone();
        if let Some(family) = &self.font_family {
            out.font_family = family.clone();
        }
        if let Some(size) = self.font_size {
            out.font_size = size.resolve(base.font_size, surface);
        }
        if let Some(color) = self.color {
            out.color = color;
        }
        if let Some(font_weight) = self.font_weight {
            out.font_weight = font_weight;
        }
        if let Some(font_style) = self.font_style {
            out.font_style = font_style;
        }
        if let Some(line_height) = self.line_height {
            out.line_height = line_height;
        }
        if let Some(letter_spacing) = self.letter_spacing {
            out.letter_spacing = letter_spacing.resolve(out.font_size, surface);
        }
        if let Some(text_align) = self.text_align {
            out.text_align = text_align;
        }
        if let Some(text_wrap) = self.text_wrap {
            out.text_wrap = text_wrap;
        }
        if let Some(text_shadow) = self.text_shadow {
            out.text_shadow = text_shadow;
        }
        if let Some(raster) = self.raster {
            out.raster = raster;
        }
        if let Some(font_variations) = &self.font_variations {
            out.font_variations = font_variations.clone();
        }
        if let Some(font_features) = &self.font_features {
            out.font_features = font_features.clone();
        }
        if let Some(text_case) = self.text_case {
            out.text_case = text_case;
        }
        if let Some(underline) = self.underline {
            out.decoration.underline = underline;
        }
        if let Some(strikethrough) = self.strikethrough {
            out.decoration.strikethrough = strikethrough;
        }
        if let Some(style) = self.decoration_style {
            out.decoration.style = style;
        }
        if let Some(offset) = self.decoration_offset {
            out.decoration.offset = offset.resolve(out.font_size, surface);
        }
        if let Some(thickness) = self.decoration_thickness {
            out.decoration.thickness = thickness.resolve(out.font_size, surface);
        }
        if let Some(color) = self.decoration_color {
            out.decoration.color = Some(color);
        }
        out
    }

    /// Whether it says nothing at all.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether anything here is a fraction of the surface, and so has to be resolved again when the surface changes size.
    pub fn uses_surface(&self) -> bool {
        self.font_size.is_some_and(TextLength::is_surface_relative)
            || self
                .letter_spacing
                .is_some_and(TextLength::is_surface_relative)
            || [self.decoration_offset, self.decoration_thickness]
                .into_iter()
                .flatten()
                .any(DecorationLength::is_surface_relative)
    }

    /// This declaration with every fraction of the surface turned into the pixels it comes to on `surface`: what a span is before a renderer, which knows no surface, reads it.
    pub fn on_surface(&self, surface: Size) -> Self {
        Self {
            font_size: self.font_size.map(|size| size.on_surface(surface)),
            letter_spacing: self
                .letter_spacing
                .map(|spacing| spacing.on_surface(surface)),
            decoration_offset: self
                .decoration_offset
                .map(|offset| offset.on_surface(surface)),
            decoration_thickness: self
                .decoration_thickness
                .map(|thickness| thickness.on_surface(surface)),
            ..self.clone()
        }
    }

    /// This declaration with every length of text it names in pixels multiplied by `factor`, as the text scale a reader chose multiplies the type: a length in `em` is of a size already scaled, and a fraction of the surface stays the surface's.
    pub fn text_scaled(&self, factor: f32) -> Self {
        use super::scale::{scale_decoration, scale_length};
        Self {
            font_size: self.font_size.map(|size| scale_length(size, factor)),
            letter_spacing: self
                .letter_spacing
                .map(|spacing| scale_length(spacing, factor)),
            decoration_offset: self
                .decoration_offset
                .map(|offset| scale_decoration(offset, factor)),
            decoration_thickness: self
                .decoration_thickness
                .map(|thickness| scale_decoration(thickness, factor)),
            ..self.clone()
        }
    }

    /// Declares the weight.
    pub fn with_font_weight(mut self, font_weight: u16) -> Self {
        self.font_weight = Some(font_weight);
        self
    }

    /// Declares the slant.
    pub fn with_font_style(mut self, font_style: FontStyle) -> Self {
        self.font_style = Some(font_style);
        self
    }

    /// Declares the ink the glyphs are painted with.
    pub fn with_color(mut self, color: impl Into<Paint>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Declares the font family.
    pub fn with_font_family(mut self, family: FontFamily) -> Self {
        self.font_family = Some(family);
        self
    }

    /// Declares the font size.
    pub fn with_font_size(mut self, font_size: impl Into<TextLength>) -> Self {
        self.font_size = Some(font_size.into());
        self
    }

    /// Declares the extra advance after each glyph.
    pub fn with_letter_spacing(mut self, letter_spacing: impl Into<TextLength>) -> Self {
        self.letter_spacing = Some(letter_spacing.into());
        self
    }

    /// Declares the pixel grid the glyphs land on.
    pub fn with_raster(mut self, raster: Raster) -> Self {
        self.raster = Some(raster);
        self
    }

    /// Declares the line height as `times` the font size.
    pub fn with_line_height(mut self, times: f32) -> Self {
        self.line_height = Some(LineHeight::Times(times));
        self
    }

    /// Declares how lines sit between the box's edges.
    pub fn with_text_align(mut self, text_align: TextAlign) -> Self {
        self.text_align = Some(text_align);
        self
    }

    /// Declares whether the text wraps.
    pub fn with_text_wrap(mut self, text_wrap: TextWrap) -> Self {
        self.text_wrap = Some(text_wrap);
        self
    }

    /// Declares where the face sits on its variation axes.
    pub fn with_font_variations(mut self, font_variations: FontVariations) -> Self {
        self.font_variations = Some(font_variations);
        self
    }

    /// Declares which OpenType features are on.
    pub fn with_font_features(mut self, font_features: FontFeatures) -> Self {
        self.font_features = Some(font_features);
        self
    }

    /// Declares the case the glyphs show.
    pub fn with_text_case(mut self, text_case: TextCase) -> Self {
        self.text_case = Some(text_case);
        self
    }

    /// Declares whether a line is drawn under the glyphs.
    pub fn with_underline(mut self, underline: bool) -> Self {
        self.underline = Some(underline);
        self
    }

    /// Declares whether a line is drawn through the glyphs.
    pub fn with_strikethrough(mut self, strikethrough: bool) -> Self {
        self.strikethrough = Some(strikethrough);
        self
    }

    /// Declares whether the underline and the strike-through are straight or wavy.
    pub fn with_decoration_style(mut self, style: DecorationStyle) -> Self {
        self.decoration_style = Some(style);
        self
    }

    /// Declares how far below the baseline the underline starts.
    pub fn with_underline_offset(mut self, offset: impl Into<DecorationLength>) -> Self {
        self.decoration_offset = Some(offset.into());
        self
    }

    /// Declares the thickness of the underline and the strike-through.
    pub fn with_decoration_thickness(mut self, thickness: impl Into<DecorationLength>) -> Self {
        self.decoration_thickness = Some(thickness.into());
        self
    }

    /// Declares the paint of the underline and the strike-through.
    pub fn with_decoration_color(mut self, color: impl Into<Paint>) -> Self {
        self.decoration_color = Some(color.into());
        self
    }
}

/// A byte range of a paragraph that styles itself differently from the paragraph.
///
/// `range` indexes the paragraph's own text, so the text stays one string — which is what lets a clamp re-shape it with an ellipsis. Runs that each owned their slice could not be cut across.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    /// The bytes of the paragraph's text it covers.
    pub range: std::ops::Range<u32>,
    /// What the range declares over the paragraph's style.
    pub over: Declared,
    /// The ground its words are drawn on, across the height of each line they take: a search match, a terminal's reversed text. A native text draws it as rects under its words and a document as the background of the range.
    pub fill: Option<Color>,
    /// Where the range takes the reader when activated: a link inside a paragraph. Each target makes it one its own way, as it does for a box (see `Destination`).
    pub link: Option<semantics_core::Destination>,
    /// The reading set above the range, its ruby: the range is the reading's base and stays on one line, and the paragraph's [`RubyStyle`](super::RubyStyle) sizes the reading.
    pub ruby: Option<std::sync::Arc<str>>,
    /// The box set among the words in place of the range, one [`OBJECT_REPLACEMENT`](super::OBJECT_REPLACEMENT): laid out as one unit no line is broken inside, standing on its line's baseline.
    pub inline: Option<super::InlineBox>,
}

impl Span {
    /// A span over `range` declaring `over`, with no ground, link, reading or box.
    pub fn new(range: std::ops::Range<u32>, over: Declared) -> Self {
        Self {
            range,
            over,
            fill: None,
            link: None,
            ruby: None,
            inline: None,
        }
    }

    /// This range drawn on a ground of `fill`.
    pub fn with_fill(mut self, fill: impl Into<Option<Color>>) -> Self {
        self.fill = fill.into();
        self
    }

    /// This range as a link to `destination`.
    pub fn linking_to(mut self, destination: semantics_core::Destination) -> Self {
        self.link = Some(destination);
        self
    }

    /// This range as the base of `reading`.
    pub fn with_ruby(mut self, reading: impl Into<std::sync::Arc<str>>) -> Self {
        self.ruby = Some(reading.into());
        self
    }

    /// This range, an [`OBJECT_REPLACEMENT`](super::OBJECT_REPLACEMENT), as the place of `held`, a box set among the words.
    pub fn holding(mut self, held: super::InlineBox) -> Self {
        self.inline = Some(held);
        self
    }
}
