use icu_locale_core::Locale;
use telar::i18n::{default_locale, use_locale};
use telar::{LocaleTag, use_regional_preferences};

/// The locale `tag` names, as the formatters and the plural rules take it.
pub(crate) fn icu_locale(tag: &LocaleTag) -> Locale {
    Locale::from(tag.identifier().clone())
}

/// The locale text is formatted in, read reactively: the active one, or with none set the installed catalog's default, as a translated string would fall back, carrying the regional preferences in force, which every formatter reads off it.
pub(crate) fn active_locale() -> Locale {
    let active = use_locale();
    let mut locale = icu_locale(active.as_ref().unwrap_or_else(|| default_locale()));
    locale.extensions.unicode.keywords = use_regional_preferences().keywords();
    locale
}
