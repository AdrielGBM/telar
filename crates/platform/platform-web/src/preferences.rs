//! The browser's [`SystemPreferences`]: media queries for appearance, `navigator.languages` for locales and the regional preferences the first carries, the root font size for the text scale and the browser's clock and time zone for the date, with the listeners that report changes.

use std::time::Duration;

use platform_core::{
    ColorScheme, LocalDate, LocaleTag, RegionalPreferences, SystemPreferences, TextScale,
};

use crate::dom;

const DARK: &str = "(prefers-color-scheme: dark)";
const LIGHT: &str = "(prefers-color-scheme: light)";
const REDUCED_MOTION: &str = "(prefers-reduced-motion: reduce)";
const MORE_CONTRAST: &str = "(prefers-contrast: more)";
const FORCED_COLORS: &str = "(forced-colors: active)";

/// Every query whose `change` event can move a field.
pub(crate) const WATCHED_QUERIES: [&str; 5] =
    [DARK, LIGHT, REDUCED_MOTION, MORE_CONTRAST, FORCED_COLORS];

/// What the page's media queries answered: `None` where the browser does not know the feature at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MediaAnswers {
    /// Whether `prefers-color-scheme: dark` matches.
    pub dark: Option<bool>,
    /// Whether `prefers-color-scheme: light` matches.
    pub light: Option<bool>,
    /// Whether `prefers-reduced-motion: reduce` matches.
    pub reduced_motion: Option<bool>,
    /// Whether `prefers-contrast: more` matches.
    pub more_contrast: Option<bool>,
    /// Whether `forced-colors: active` matches.
    pub forced_colors: Option<bool>,
}

impl MediaAnswers {
    /// A forced-colors mode is the platform's own high-contrast theme (Windows' contrast themes reach a page this way), so it counts as asking for more contrast.
    pub fn into_preferences(
        self,
        locales: Vec<LocaleTag>,
        regional: RegionalPreferences,
        text_scale: TextScale,
        today: Option<LocalDate>,
    ) -> SystemPreferences {
        let color_scheme = match (self.dark, self.light) {
            (Some(true), _) => Some(ColorScheme::Dark),
            (_, Some(true)) => Some(ColorScheme::Light),
            _ => None,
        };
        let high_contrast = match (self.more_contrast, self.forced_colors) {
            (None, None) => None,
            (more, forced) => Some(more.unwrap_or(false) || forced.unwrap_or(false)),
        };
        SystemPreferences {
            color_scheme,
            reduced_motion: self.reduced_motion,
            high_contrast,
            locales,
            regional,
            text_scale,
            today,
        }
    }
}

/// Everything the page can see right now.
pub fn read() -> SystemPreferences {
    let languages = languages();
    // A browser derives the week and the clock of a language from its tag alone, as the active locale does, so only what a tag spells out was set by anybody.
    let regional = languages
        .first()
        .map(|language| RegionalPreferences::of_platform_tag(language))
        .unwrap_or_default();
    MediaAnswers {
        dark: matches(DARK),
        light: matches(LIGHT),
        reduced_motion: matches(REDUCED_MOTION),
        more_contrast: matches(MORE_CONTRAST),
        forced_colors: matches(FORCED_COLORS),
    }
    .into_preferences(
        platform_core::platform_locales(languages),
        regional,
        root_text_scale(),
        today(),
    )
}

// A browser that does not know a media feature parses the whole query to `not all`, which is how "unsupported" is told apart from "does not match".
pub(crate) fn matches(query: &str) -> Option<bool> {
    let list = media_query(query)?;
    (list.media() != "not all").then(|| list.matches())
}

/// The font size every browser gives the root element until its reader changes it, in CSS pixels.
const DEFAULT_ROOT_FONT_SIZE: f32 = 16.0;

/// The reader's text size setting: the root element's computed font size over the browser's default. Unscaled where the page cannot be asked.
fn root_text_scale() -> TextScale {
    let root = dom::document().document_element();
    let computed = root.and_then(|root| dom::window().get_computed_style(&root).ok().flatten());
    computed
        .and_then(|style| style.get_property_value("font-size").ok())
        .and_then(|size| size.strip_suffix("px")?.parse::<f32>().ok())
        .and_then(|size| TextScale::new(size / DEFAULT_ROOT_FONT_SIZE))
        .unwrap_or(TextScale::UNSCALED)
}

pub fn media_query(query: &str) -> Option<web_sys::MediaQueryList> {
    dom::window().match_media(query).ok().flatten()
}

fn languages() -> Vec<String> {
    let navigator = dom::window().navigator();
    let listed: Vec<String> = navigator
        .languages()
        .iter()
        .filter_map(|language| language.as_string())
        .filter(|language| !language.is_empty())
        .collect();
    match listed.is_empty() {
        true => navigator.language().into_iter().collect(),
        false => listed,
    }
}

/// The date it is where the reader is, by the browser's clock and time zone.
fn today() -> Option<LocalDate> {
    let now = js_sys::Date::new_0();
    LocalDate::new(
        i32::try_from(now.get_full_year()).ok()?,
        u8::try_from(now.get_month() + 1).ok()?,
        u8::try_from(now.get_date()).ok()?,
    )
}

/// The reader's day, kept to tell when the next one begins.
pub(crate) struct Day {
    /// When the next day begins, in milliseconds since the epoch.
    ends: f64,
}

impl Day {
    /// The day it is now, or `None` when the browser's clock gives no date.
    pub(crate) fn now() -> Option<Self> {
        let now = js_sys::Date::new_0();
        // A day past the month's last rolls into the next month, and a midnight a time zone change skips becomes the first moment the next day has.
        let ends = js_sys::Date::new_with_year_month_day(
            now.get_full_year(),
            now.get_month() as i32,
            now.get_date() as i32 + 1,
        )
        .get_time();
        ends.is_finite().then_some(Self { ends })
    }

    /// Whether the next day has begun, by the wall clock, so a turn after the machine slept sees it even when the timeout set for it has not fired.
    pub(crate) fn has_ended(&self) -> bool {
        js_sys::Date::now() >= self.ends
    }

    /// How long until the next day begins.
    pub(crate) fn left(&self) -> Duration {
        Duration::from_secs_f64(((self.ends - js_sys::Date::now()) / 1000.0).max(0.0))
    }
}
