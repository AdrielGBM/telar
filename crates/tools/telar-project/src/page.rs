//! The names a packaged page and the app running in it agree on: what the page writes, the browser runtime looks up by the same constant.

use crate::protocol::{UnknownValue, parse_word};

/// The id of the element the page sets aside for the app to fill.
pub const HOST_ELEMENT_ID: &str = "telar-root";

/// The `name` of the meta tag that says where the build's files live, relative to the page.
pub const ASSETS_META_NAME: &str = "telar-assets";

/// What a font preload carries to name the family its face answers to.
pub const FONT_FAMILY_ATTRIBUTE: &str = "data-telar-family";

/// What a font preload carries to say the weights its face covers, as `font-weight` in its `@font-face` does.
pub const FONT_WEIGHT_ATTRIBUTE: &str = "data-telar-weight";

/// What a font preload carries to say the slant its face is drawn with, as `font-style` in its `@font-face` does.
pub const FONT_STYLE_ATTRIBUTE: &str = "data-telar-style";

/// The page setting saying how the app draws, whose values are [`PageRenderer`]'s.
pub const RENDERER_SETTING: &str = "renderer";

/// How the page asks the app to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageRenderer {
    /// Pixels on a canvas, through WebGPU.
    Canvas,
    /// Real elements, laid out by CSS.
    #[default]
    Dom,
}

impl PageRenderer {
    /// Every renderer, in a fixed order.
    pub const ALL: [Self; 2] = [Self::Canvas, Self::Dom];

    /// The word the page setting spells the renderer as.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Canvas => "canvas",
            Self::Dom => "dom",
        }
    }

    /// The renderer `word` names, as [`Self::as_str`] spells it.
    pub fn parse(word: &str) -> Result<Self, UnknownValue> {
        parse_word(&Self::ALL, Self::as_str, word)
    }

    /// The renderer a page setting names; an absent or blank setting is the default.
    pub fn from_setting(setting: Option<&str>) -> Result<Self, UnknownValue> {
        match setting.map(str::trim) {
            None | Some("") => Ok(Self::default()),
            Some(word) => Self::parse(word),
        }
    }
}

#[cfg(test)]
#[path = "page.test.rs"]
mod tests;
