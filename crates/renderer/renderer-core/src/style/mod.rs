//! The style types: what a box, a path and a run of text are painted with.

use std::num::NonZeroU16;
use std::sync::Arc;

use semantics_core::{Direction, LocaleTag};

mod css_string;
mod dash;
mod declared;
mod decoration;
mod font_fit;
mod font_settings;
mod gradient;
mod inline_box;
mod links;
mod paint;
mod paragraph_marks;
mod ruby;
mod scale;
mod shape;
mod span_segments;
mod text_case;
mod text_length;

pub use css_string::css_string;
pub use dash::Dash;
pub use declared::{Declared, Span};
pub use decoration::{
    DecorationLength, DecorationMetric, DecorationStyle, TextDecoration, WAVY_UNDERLINE_DEPTH,
};
pub use font_fit::{FitWidth, FontFit};
pub use font_settings::{FontFeatures, FontTag, FontVariations};
pub use gradient::{Gradient, GradientKind, GradientStop, GradientStops, ResolvedGradient};
pub use inline_box::{InlineBox, OBJECT_REPLACEMENT, between_boxes, inline_boxes};
pub use links::{SpanLink, link_at, links_among};
pub use paint::{FillRule, LineCap, LineJoin, MITER_LIMIT, Paint, Shadow, Stroke};
pub use ruby::{RubyFit, RubyStyle, WORD_JOINER, ruby_inline};
pub use shape::{
    Border, BorderKind, PathStyle, RectStyle, ShapeStyle, UnpaintedFrame, border_inner_shape,
};
pub use span_segments::{Segment, span_segments};
pub use text_case::{CasedText, TextCase, case_text};
pub use text_length::TextLength;

/// Horizontal alignment of text within its box. `Start` is the start of the style's [`direction`](TextStyle::direction): left reading left to right, right reading right to left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// Flush with the start edge of the writing direction.
    #[default]
    Start,
    /// Centered between the box's edges.
    Center,
    /// Flush with the end edge of the writing direction.
    End,
    /// Spread so every line but the last fills the box's width.
    Justify,
}

/// How samples meet the pixel grid — for glyphs and for pictures alike.
///
/// One property for text and images, because it is one question: a pixel-art application says `raster:pixel` once and every glyph and every picture beneath it lands on whole pixels.
///
/// An axis of the style, like weight or slant — not a mode the whole renderer enters. Shaping, wrapping, bidi and the font stack are the same either way; only where a sample lands and how its coverage is resolved change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Raster {
    /// Subpixel origins and blended coverage: the sharpest text a screen can show at UI sizes, and a bilinear filter for a picture drawn at anything but its own size.
    #[default]
    Smooth,
    /// Whole-pixel origins and coverage resolved to on or off; nearest-neighbor for a picture.
    ///
    /// What artwork drawn on a pixel grid needs: a glyph shared between two columns, or an edge left half-lit, is the grid the artist drew being taken apart. With a face designed at the size it is used, this reproduces a bitmap font's output without Telar growing a second font format — cosmic-text still shapes, wraps and falls back exactly as before.
    Pixel,
}

/// The slant of a face.
///
/// Three-valued rather than an `italic: bool`, because the shaper already models all three and only two were ever reachable: cosmic-text has `Style::Oblique`, and nothing could ask for it. A boolean named after a three-valued property would have been a worse name than the one it replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontStyle {
    /// Upright.
    #[default]
    Normal,
    /// A face drawn as italic.
    Italic,
    /// A slanted upright face, where italic is a differently drawn one.
    Oblique,
}

impl FontStyle {
    /// Every slant, in a fixed order.
    pub const ALL: [Self; 3] = [Self::Normal, Self::Italic, Self::Oblique];

    /// The keyword CSS `font-style` names the slant by.
    pub const fn css_name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Italic => "italic",
            Self::Oblique => "oblique",
        }
    }

    /// The slant the CSS keyword `name` names, as [`css_name`](Self::css_name) spells it; `None` for any other word.
    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.css_name() == name)
    }
}

/// Whether text wraps into its box or keeps one line whatever width it is given.
///
/// [`NoWrap`](Self::NoWrap) is what a label in a toolbar, a status bar or a table cell wants: it is a *name*, and a name broken across two lines to fit a column reads as two things. Wrapping is right for prose and wrong for everything that is really a token, so it belongs to the style rather than the box — the same text is a label in one place and a paragraph in another.
///
/// Positive rather than a `no_wrap: bool`, and named apart from the container's `wrap:` (which is flex-wrap) that its old spelling was one character away from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextWrap {
    /// Wraps onto further lines to fit the box's width.
    #[default]
    Wrap,
    /// Stays on one line whatever width the box has.
    NoWrap,
}

/// The height of a line, as a multiple of the font size.
///
/// A value rather than an `Option<f32>`, because a property that flows down a tree has to be able to tell "nobody said" from "somebody said: the font's own" — and an `Option` inside a partial style would nest two different meanings of nothing. CSS spells the same distinction `line-height: normal`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LineHeight {
    /// Whatever the shaper's natural line height is for the face and size.
    #[default]
    Natural,
    /// A multiple of the font size.
    Times(f32),
}

impl LineHeight {
    /// The multiple to apply, or `None` for the shaper's own.
    pub fn factor(self) -> Option<f32> {
        match self {
            LineHeight::Natural => None,
            LineHeight::Times(n) => Some(n),
        }
    }
}

/// A shadow cast behind the glyphs, or none.
///
/// Carries its own absence for the same reason [`LineHeight`] does. Named apart from `RectStyle`'s shadow, which is the identical type on a field of the identical name — but one inherits and the other must never, so under a cascade a bare `shadow:` could not be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TextShadow {
    /// No shadow.
    #[default]
    None,
    /// A shadow cast behind the glyphs.
    Cast(Shadow),
}

impl TextShadow {
    /// The shadow, or `None` when there is none.
    pub fn cast(self) -> Option<Shadow> {
        match self {
            TextShadow::None => None,
            TextShadow::Cast(shadow) => Some(shadow),
        }
    }
}

/// How text ends when it does not fit.
///
/// One decision, so one type, and text that is not clamped has none: [`TextStyle::clamp`] is `None`. An ellipsis with no line limit and a limit of zero lines are not representable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Clamp {
    /// The most lines the text takes.
    pub max: NonZeroU16,
    /// Mark the cut with `…` rather than letting the text stop mid-word; under [`TextWrap::NoWrap`] it also cuts each line kept that runs past its box, where the box ends.
    pub ellipsis: bool,
}

impl Clamp {
    /// The line limit, for the shaper's "did this overflow" question.
    pub fn max_lines(self) -> usize {
        usize::from(self.max.get())
    }
}

/// Which face a run of text shapes in.
///
/// [`SansSerif`](Self::SansSerif) is whatever the surface's font configuration resolves it to — the application's own family, an OEM stack, or the platform's default — and it is a *value* rather than a `None` on purpose: a property that flows down a tree has to be able to tell "nobody named a family" from "somebody named the default one", and an `Option` collapses those into the same thing.
///
/// The other bare variants are the CSS generic families (`serif`, `monospace`, `system-ui`, `cursive`, `fantasy`), each a value rather than a string, so a backend translates it instead of pattern-matching text: web-dom emits the CSS keyword unquoted, the shaper resolves it to an installed face. [`Stack`](Self::Stack) orders several of these (bare or [`Named`](Self::Named)) as one property, tried in turn — the same idea as CSS's comma list, and walked the same way: web-dom hands the whole list to the browser and the GPU/software shaper walks it against its own font database, setting each letter in the first member that has it. TUI ignores the whole property, the same as it ignores every other axis a character cell has no room for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum FontFamily {
    /// The generic sans-serif family, as the surface's font configuration resolves it.
    #[default]
    SansSerif,
    /// The generic serif family.
    Serif,
    /// The generic monospace family.
    Monospace,
    /// The platform's UI font — `system-ui` in CSS. No shaper backend keys a face to it directly, so it resolves like [`SansSerif`](Self::SansSerif); kept distinct because a web author can still tell the two apart in the generated CSS.
    SystemUi,
    /// The generic cursive family.
    Cursive,
    /// The generic fantasy family.
    Fantasy,
    /// A face called by this exact name, never read as a generic; see [`named`](FontFamily::named).
    Named(Arc<str>),
    /// An ordered fallback list. Built by [`FontFamily::stack`] rather than in the open, so a list of one collapses to that family instead of carrying a `Stack` nobody asked for.
    Stack(Arc<[FontFamily]>),
}

impl FontFamily {
    /// `families` in order, first-preferred first. A single family collapses to itself and an empty list to the default, so `Stack` is only ever the two-or-more case a fallback chain actually is.
    pub fn stack(families: impl IntoIterator<Item = FontFamily>) -> FontFamily {
        let families: Vec<FontFamily> = families.into_iter().collect();
        match families.len() {
            0 => FontFamily::default(),
            1 => families.into_iter().next().expect("len checked above"),
            _ => FontFamily::Stack(families.into()),
        }
    }

    /// This family, or its first preference when it is a [`Stack`](Self::Stack) — for a caller that genuinely has no notion of fallback and only ever wants the author's first choice. The GPU/software shaper does not use this: it walks the whole stack against its own font database instead, the same as a browser walks a CSS `font-family` list.
    pub fn primary(&self) -> &FontFamily {
        match self {
            FontFamily::Stack(families) => {
                families.first().map(FontFamily::primary).unwrap_or(self)
            }
            other => other,
        }
    }

    /// The face called `name`, taken as a face's name whatever it spells: a generic is one of the bare variants, never a name, so `named("monospace")` asks for a face that is called that.
    pub fn named(name: impl Into<Arc<str>>) -> FontFamily {
        FontFamily::Named(name.into())
    }

    /// The families a letter is looked for in, first-preferred first: every member of a [`Stack`](Self::Stack), with a stack among them opened out, and the default after a bare name, which says no fallback of its own. Only a letter none of them has comes from the platform's fallbacks.
    pub fn tried(&self) -> Vec<&FontFamily> {
        fn open<'a>(family: &'a FontFamily, out: &mut Vec<&'a FontFamily>) {
            match family {
                FontFamily::Stack(members) => members.iter().for_each(|member| open(member, out)),
                leaf => out.push(leaf),
            }
        }
        let mut tried = Vec::new();
        open(self, &mut tried);
        if let FontFamily::Named(_) = self {
            tried.push(&FontFamily::SansSerif);
        }
        tried
    }

    /// The faces this family names, in the order they are tried; the generics it falls back on are not among them.
    pub fn named_faces(&self) -> Vec<&str> {
        match self {
            FontFamily::Named(name) => vec![name],
            FontFamily::Stack(families) => {
                families.iter().flat_map(FontFamily::named_faces).collect()
            }
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
/// The complete style a run of text is drawn with: face, size, weight, color, alignment and wrapping.
pub struct TextStyle {
    /// The size of the em, in logical pixels.
    pub font_size: f32,
    /// The ink the glyphs are painted with. A `Paint` rather than a `Color`, the way modern CSS `color:` also accepts more than a plain color.
    pub color: Paint,
    /// A shadow behind the glyphs. See [`TextShadow`].
    pub text_shadow: TextShadow,
    /// The face to shape in. See [`FontFamily`].
    pub font_family: FontFamily,
    /// OpenType weight axis: 400 is normal, 700 is bold. Draws the nearest weight the family has, without making up one it lacks.
    pub font_weight: u16,
    /// The slant of the face. See [`FontStyle`].
    pub font_style: FontStyle,
    /// How lines sit between the box's left and right edges. See [`TextAlign`].
    pub text_align: TextAlign,
    /// The direction the paragraph is read in, its box's unless [`direction_from_text`](Self::direction_from_text): the edge [`TextAlign::Start`] puts its lines against, and the order its runs written in either direction are set in, whatever its first letter is written in.
    pub direction: Direction,
    /// Whether [`direction`](Self::direction) is the paragraph's own, taken from its first strong letter by [`with_direction_of`](Self::with_direction_of), rather than its box's: a target that sets text in the direction of the boxes around it is told it on the text.
    pub direction_from_text: bool,
    /// How the text ends when it does not fit, or `None` for text that takes every line it needs. See [`Clamp`].
    pub clamp: Option<Clamp>,
    /// The height of a line, as a multiple of `font_size`. See [`LineHeight`].
    pub line_height: LineHeight,
    /// Extra advance in logical pixels added after each glyph. `0.0` uses the font's natural advances.
    pub letter_spacing: f32,
    /// Which grid the glyphs land on. See [`Raster`].
    pub raster: Raster,
    /// Whether the text wraps into its box. See [`TextWrap`].
    pub text_wrap: TextWrap,
    /// Where the face sits on its variation axes. See [`FontVariations`].
    pub font_variations: FontVariations,
    /// Which OpenType features are on. See [`FontFeatures`].
    pub font_features: FontFeatures,
    /// The case the glyphs show. See [`TextCase`].
    pub text_case: TextCase,
    /// The line drawn along the glyphs. See [`TextDecoration`].
    pub decoration: TextDecoration,
    /// The language the text is written in, whose rules [`text_case`](Self::text_case) follows; `None` takes the language-neutral ones.
    pub lang: Option<LocaleTag>,
    /// How the readings its spans carry are sized. See [`RubyStyle`].
    pub ruby: RubyStyle,
}

impl TextStyle {
    /// A style of `font_size` logical pixels in `color`, with every other property at its default: sans-serif, regular weight, upright, start-aligned, wrapping and unclamped.
    pub fn new(font_size: f32, color: impl Into<Paint>) -> Self {
        Self {
            font_size,
            color: color.into(),
            text_shadow: TextShadow::None,
            font_family: FontFamily::SansSerif,
            font_weight: 400,
            font_style: FontStyle::Normal,
            text_align: TextAlign::Start,
            direction: Direction::Ltr,
            direction_from_text: false,
            clamp: None,
            line_height: LineHeight::Natural,
            letter_spacing: 0.0,
            raster: Raster::Smooth,
            text_wrap: TextWrap::Wrap,
            font_variations: FontVariations::default(),
            font_features: FontFeatures::default(),
            text_case: TextCase::AsWritten,
            decoration: TextDecoration::default(),
            lang: None,
            ruby: RubyStyle::default(),
        }
    }

    /// Keeps the text on one line; see [`TextWrap`].
    pub fn with_text_wrap(mut self, text_wrap: TextWrap) -> Self {
        self.text_wrap = text_wrap;
        self
    }

    /// Sets [`font_size`](Self::font_size), in logical pixels.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// The size `font_size` names on a surface of `surface`: `em` of the size this style had, a fraction of the surface of `surface`.
    pub fn with_font_size_in(
        mut self,
        font_size: TextLength,
        surface: geometry_core::Size,
    ) -> Self {
        self.font_size = font_size.resolve(self.font_size, surface);
        self
    }

    /// The tracking `letter_spacing` names on a surface of `surface`: `em` of this style's size.
    pub fn with_letter_spacing_in(
        mut self,
        letter_spacing: TextLength,
        surface: geometry_core::Size,
    ) -> Self {
        self.letter_spacing = letter_spacing.resolve(self.font_size, surface);
        self
    }

    /// Sets the ink the glyphs are painted with.
    pub fn with_color(mut self, color: impl Into<Paint>) -> Self {
        self.color = color.into();
        self
    }

    /// Sets the OpenType weight, where 400 is normal and 700 is bold.
    pub fn with_font_weight(mut self, font_weight: u16) -> Self {
        self.font_weight = font_weight;
        self
    }

    /// Whether text in `self` and in `other` takes the same room: everything but the paint. A change that leaves this true costs a repaint; one that makes it false costs a measure.
    pub fn same_extent(&self, other: &Self) -> bool {
        self.font_size == other.font_size
            && self.font_family == other.font_family
            && self.font_weight == other.font_weight
            && self.font_style == other.font_style
            && self.text_align == other.text_align
            && self.clamp == other.clamp
            && self.line_height == other.line_height
            && self.letter_spacing == other.letter_spacing
            && self.raster == other.raster
            && self.text_wrap == other.text_wrap
            && self.font_variations == other.font_variations
            && self.font_features == other.font_features
            && self.text_case == other.text_case
            && self.lang == other.lang
            && self.ruby == other.ruby
    }

    /// Sets where the face sits on its variation axes. See [`FontVariations`].
    pub fn with_font_variations(mut self, font_variations: FontVariations) -> Self {
        self.font_variations = font_variations;
        self
    }

    /// Sets which OpenType features are on. See [`FontFeatures`].
    pub fn with_font_features(mut self, font_features: FontFeatures) -> Self {
        self.font_features = font_features;
        self
    }

    /// Sets the case the glyphs show. See [`TextCase`].
    pub fn with_text_case(mut self, text_case: TextCase) -> Self {
        self.text_case = text_case;
        self
    }

    /// Sets the whole decoration drawn along the glyphs. See [`TextDecoration`].
    pub fn with_decoration(mut self, decoration: TextDecoration) -> Self {
        self.decoration = decoration;
        self
    }

    /// Draws a line under the glyphs, or takes it away. See [`TextDecoration`].
    pub fn with_underline(mut self, underline: bool) -> Self {
        self.decoration.underline = underline;
        self
    }

    /// Draws a line through the glyphs, or takes it away. See [`TextDecoration`].
    pub fn with_strikethrough(mut self, strikethrough: bool) -> Self {
        self.decoration.strikethrough = strikethrough;
        self
    }

    /// Draws the underline and the strike-through straight or as a wave. See [`DecorationStyle`].
    pub fn with_decoration_style(mut self, style: DecorationStyle) -> Self {
        self.decoration.style = style;
        self
    }

    /// Sets how far below the baseline the underline starts, in logical pixels.
    pub fn with_underline_offset(mut self, px: f32) -> Self {
        self.decoration.offset = DecorationMetric::Px(px);
        self
    }

    /// The underline offset `offset` names on a surface of `surface`: `em` of this style's size.
    pub fn with_underline_offset_in(
        mut self,
        offset: TextLength,
        surface: geometry_core::Size,
    ) -> Self {
        self.decoration.offset = DecorationMetric::Px(offset.resolve(self.font_size, surface));
        self
    }

    /// Sets the thickness of the underline and the strike-through in logical pixels.
    pub fn with_decoration_thickness(mut self, px: f32) -> Self {
        self.decoration.thickness = DecorationMetric::Px(px);
        self
    }

    /// The thickness of the underline and the strike-through `thickness` names on a surface of `surface`: `em` of this style's size.
    pub fn with_decoration_thickness_in(
        mut self,
        thickness: TextLength,
        surface: geometry_core::Size,
    ) -> Self {
        self.decoration.thickness =
            DecorationMetric::Px(thickness.resolve(self.font_size, surface));
        self
    }

    /// Paints the underline and the strike-through in `color` instead of the text's own.
    pub fn with_decoration_color(mut self, color: impl Into<Paint>) -> Self {
        self.decoration.color = Some(color.into());
        self
    }

    /// Sizes the readings its spans carry. See [`RubyStyle`].
    pub fn with_ruby(mut self, ruby: RubyStyle) -> Self {
        self.ruby = ruby;
        self
    }

    /// Reads the paragraph in `direction`; see [`direction`](Self::direction).
    pub fn with_direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self.direction_from_text = false;
        self
    }

    /// Reads the paragraph in the direction `text`'s first strong letter is written in ([`Direction::of_text`]), as a document's `dir="auto"` does, and in the one it has where `text` has no such letter: a Latin `https://` stays left to right on a right-to-left page, and an Arabic hint right to left in a field that reads left to right.
    pub fn with_direction_of(mut self, text: &str) -> Self {
        self.direction = Direction::of_text(text).unwrap_or(self.direction);
        self.direction_from_text = true;
        self
    }

    /// Sets the language whose rules [`text_case`](Self::text_case) follows.
    pub fn with_lang(mut self, lang: LocaleTag) -> Self {
        self.lang = Some(lang);
        self
    }

    /// Shapes this text in `family` instead of the configured sans-serif face.
    pub fn with_font_family(mut self, family: FontFamily) -> Self {
        self.font_family = family;
        self
    }

    /// Drops a shadow behind the glyphs — what keeps text legible over an image the style knows nothing about.
    pub fn with_text_shadow(mut self, shadow: Shadow) -> Self {
        self.text_shadow = TextShadow::Cast(shadow);
        self
    }

    /// Sets the slant of the face. See [`FontStyle`].
    pub fn with_font_style(mut self, font_style: FontStyle) -> Self {
        self.font_style = font_style;
        self
    }

    /// Sets how lines sit between the box's edges. See [`TextAlign`].
    pub fn with_text_align(mut self, text_align: TextAlign) -> Self {
        self.text_align = text_align;
        self
    }

    /// Clamps the text to `max` lines, marking the cut with `…` when `ellipsis`.
    pub fn with_clamp(mut self, max: NonZeroU16, ellipsis: bool) -> Self {
        self.clamp = Some(Clamp { max, ellipsis });
        self
    }

    /// Sets the line height to `times` the font size.
    pub fn with_line_height(mut self, times: f32) -> Self {
        self.line_height = LineHeight::Times(times);
        self
    }

    /// Sets the extra advance after each glyph, in logical pixels.
    pub fn with_letter_spacing(mut self, letter_spacing: f32) -> Self {
        self.letter_spacing = letter_spacing;
        self
    }

    /// Puts the glyphs on whole pixels with coverage resolved to on or off. See [`Raster`].
    pub fn with_raster(mut self, raster: Raster) -> Self {
        self.raster = raster;
        self
    }
}

/// Turning a logical-pixel value into physical pixels, for backends that do not fold the scale into a shader.
pub trait Scale: Sized {
    /// The value with every length it holds multiplied by `sf`, the physical pixels per logical pixel.
    fn scale(self, sf: f32) -> Self;
}

#[cfg(test)]
#[path = "style.test.rs"]
mod tests;
