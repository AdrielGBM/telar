//! The pairs the catalog draws one color token on another, and the contrast each owes: the table a theme is checked against, at the regular contrast and at the high contrast a person can ask for.

use std::fmt;
use std::rc::Rc;

use geometry_core::{BODY_TEXT_CONTRAST, Color, ENHANCED_TEXT_CONTRAST, NON_TEXT_CONTRAST};

use crate::ThemeTokens;
use crate::high_contrast::{HIGH_CONTRAST_BOUNDARY, HighContrast};

/// A color token of [`ThemeTokens`] that the contrast table names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorToken {
    /// `ink`, the default text color.
    Ink,
    /// `muted`, secondary text.
    Muted,
    /// `primary`, the accent.
    Primary,
    /// `on_primary`, ink drawn on `primary`.
    OnPrimary,
    /// `success`, the success status color.
    Success,
    /// `warning`, the warning status color.
    Warning,
    /// `info`, the informational status color.
    Info,
    /// `error`, the error status color.
    Error,
    /// `on_error`, ink drawn on `error`.
    OnError,
    /// `inverse_ink`, ink drawn on `inverse_surface`.
    InverseInk,
    /// `inverse_surface`, the background that inverts the scheme, with `inverse_ink` on it.
    InverseSurface,
    /// `control_border`, the frame of a control at rest.
    ControlBorder,
    /// `focus_ring`, the keyboard focus ring.
    FocusRing,
    /// `focus_ring_invalid`, that ring on a control whose value is wrong.
    FocusRingInvalid,
    /// `surface`, the base background.
    Surface,
    /// `surface_alt`, the background of a raised or secondary region, laid over `surface`.
    SurfaceAlt,
    /// `highlight_low`, the wash of a row under the pointer, laid over `surface`.
    HighlightLow,
    /// `highlight_med`, the wash of a selected row, laid over `surface`.
    HighlightMed,
}

impl ColorToken {
    /// The name of the token's method on [`ThemeTokens`], which is also the field a derived theme sets it with.
    pub fn name(self) -> &'static str {
        match self {
            ColorToken::Ink => "ink",
            ColorToken::Muted => "muted",
            ColorToken::Primary => "primary",
            ColorToken::OnPrimary => "on_primary",
            ColorToken::Success => "success",
            ColorToken::Warning => "warning",
            ColorToken::Info => "info",
            ColorToken::Error => "error",
            ColorToken::OnError => "on_error",
            ColorToken::InverseInk => "inverse_ink",
            ColorToken::InverseSurface => "inverse_surface",
            ColorToken::ControlBorder => "control_border",
            ColorToken::FocusRing => "focus_ring",
            ColorToken::FocusRingInvalid => "focus_ring_invalid",
            ColorToken::Surface => "surface",
            ColorToken::SurfaceAlt => "surface_alt",
            ColorToken::HighlightLow => "highlight_low",
            ColorToken::HighlightMed => "highlight_med",
        }
    }

    /// The token as `tokens` answer it, laid over their `surface`, which is how every one of them is seen.
    pub fn of(self, tokens: &dyn ThemeTokens) -> Color {
        let color = match self {
            ColorToken::Ink => tokens.ink(),
            ColorToken::Muted => tokens.muted(),
            ColorToken::Primary => tokens.primary(),
            ColorToken::OnPrimary => tokens.on_primary(),
            ColorToken::Success => tokens.success(),
            ColorToken::Warning => tokens.warning(),
            ColorToken::Info => tokens.info(),
            ColorToken::Error => tokens.error(),
            ColorToken::OnError => tokens.on_error(),
            ColorToken::InverseInk => tokens.inverse_ink(),
            ColorToken::InverseSurface => tokens.inverse_surface(),
            ColorToken::ControlBorder => tokens.control_border(),
            ColorToken::FocusRing => tokens.focus_ring(),
            ColorToken::FocusRingInvalid => tokens.focus_ring_invalid(),
            ColorToken::Surface => tokens.surface(),
            ColorToken::SurfaceAlt => tokens.surface_alt(),
            ColorToken::HighlightLow => tokens.highlight_low(),
            ColorToken::HighlightMed => tokens.highlight_med(),
        };
        color.over(tokens.surface())
    }
}

/// How much contrast a token set is held to: the regular WCAG AA minima, or the higher ones owed to a person who asked the system or the app for more contrast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContrastLevel {
    /// The regular WCAG AA minima.
    Standard,
    /// The higher minima owed to a person who asked for more contrast.
    High,
}

/// What a component draws a token as, which decides the contrast it owes what it is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContrastUse {
    /// Text, or a glyph read as text.
    Text,
    /// What tells a control from what it sits on: its frame at rest, or the keyboard's ring.
    ControlBoundary,
}

impl ContrastUse {
    /// The least contrast ratio this use owes at `level`: 4.5:1 for text and 3:1 for a boundary at the standard level, 7:1 and 4.5:1 at the high one.
    pub fn minimum(self, level: ContrastLevel) -> f32 {
        match (self, level) {
            (ContrastUse::Text, ContrastLevel::Standard) => BODY_TEXT_CONTRAST,
            (ContrastUse::Text, ContrastLevel::High) => ENHANCED_TEXT_CONTRAST,
            (ContrastUse::ControlBoundary, ContrastLevel::Standard) => NON_TEXT_CONTRAST,
            (ContrastUse::ControlBoundary, ContrastLevel::High) => HIGH_CONTRAST_BOUNDARY,
        }
    }
}

/// One token the catalog draws on another, and what it draws it as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContrastPair {
    /// The token being drawn.
    pub drawn: ColorToken,
    /// The token it is drawn on.
    pub on: ColorToken,
    /// What the token is drawn as, which sets the contrast it owes.
    pub used: ContrastUse,
}

const fn pair(drawn: ColorToken, on: ColorToken, used: ContrastUse) -> ContrastPair {
    ContrastPair { drawn, on, used }
}

/// Every pair the catalog draws one token on another. `surface_alt` and the washes are seen laid over `surface`.
pub const CONTRAST_PAIRS: &[ContrastPair] = {
    use ColorToken::*;
    use ContrastUse::*;
    &[
        pair(Ink, Surface, Text),
        pair(Ink, SurfaceAlt, Text),
        pair(Muted, Surface, Text),
        pair(Muted, SurfaceAlt, Text),
        pair(Primary, Surface, Text),
        pair(Primary, SurfaceAlt, Text),
        pair(Success, Surface, Text),
        pair(Success, SurfaceAlt, Text),
        pair(Warning, Surface, Text),
        pair(Warning, SurfaceAlt, Text),
        pair(Info, Surface, Text),
        pair(Info, SurfaceAlt, Text),
        pair(Error, Surface, Text),
        pair(Error, SurfaceAlt, Text),
        pair(OnPrimary, Primary, Text),
        pair(OnError, Error, Text),
        pair(InverseInk, InverseSurface, Text),
        pair(ControlBorder, Surface, ControlBoundary),
        pair(ControlBorder, SurfaceAlt, ControlBoundary),
        pair(ControlBorder, HighlightLow, ControlBoundary),
        pair(ControlBorder, HighlightMed, ControlBoundary),
        pair(FocusRing, Surface, ControlBoundary),
        pair(FocusRingInvalid, Surface, ControlBoundary),
    ]
};

/// A pair of the table that falls short of what it owes at a level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContrastShortfall {
    /// The pair that falls short.
    pub pair: ContrastPair,
    /// The level at which it falls short.
    pub level: ContrastLevel,
    /// The ratio the pair reaches.
    pub ratio: f32,
}

impl fmt::Display for ContrastShortfall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ContrastPair { drawn, on, used } = self.pair;
        write!(
            f,
            "{level:?} contrast: {drawn} on {on} is {ratio:.2}:1, {used:?} needs {minimum}:1",
            level = self.level,
            drawn = drawn.name(),
            on = on.name(),
            ratio = self.ratio,
            minimum = used.minimum(self.level),
        )
    }
}

/// Every pair of [`CONTRAST_PAIRS`] that `theme` falls short on: as the theme answers it at [`ContrastLevel::Standard`], and as the high-contrast set derived from it answers it at [`ContrastLevel::High`]. Empty for a theme the catalog reads well in.
///
/// A token that follows the light/dark mode answers for the mode in force where this is called, so a theme with both is checked once in each.
pub fn contrast_shortfalls<T: ThemeTokens>(theme: T) -> Vec<ContrastShortfall> {
    let standard: Rc<dyn ThemeTokens> = Rc::new(theme);
    let high = HighContrast(Rc::clone(&standard));
    let mut shortfalls = shortfalls_at(&*standard, ContrastLevel::Standard);
    shortfalls.extend(shortfalls_at(&high, ContrastLevel::High));
    shortfalls
}

fn shortfalls_at(tokens: &dyn ThemeTokens, level: ContrastLevel) -> Vec<ContrastShortfall> {
    CONTRAST_PAIRS
        .iter()
        .filter_map(|&pair| {
            let ratio = pair.drawn.of(tokens).contrast_ratio(pair.on.of(tokens));
            (ratio < pair.used.minimum(level)).then_some(ContrastShortfall { pair, level, ratio })
        })
        .collect()
}

#[cfg(test)]
#[path = "contrast.test.rs"]
mod tests;
