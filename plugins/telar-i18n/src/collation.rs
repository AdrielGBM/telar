use icu_collator::options::CollatorOptions;
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorPreferences};
use telar::i18n::{BuiltinCollation, Collation, CollationKey, LocaleTag, set_collation};

use crate::locale::icu_locale;

/// The CLDR order of words for every locale ICU4X has data for, digits read as the number they spell, as a [`Collation`] for whatever is sorted by its names.
pub struct CldrCollation;

impl Collation for CldrCollation {
    fn key(&self, locale: &LocaleTag, text: &str) -> CollationKey {
        let mut preferences = CollatorPreferences::from(&icu_locale(locale));
        preferences.numeric_ordering = Some(CollationNumericOrdering::True);
        let Ok(collator) = Collator::try_new(preferences, CollatorOptions::default()) else {
            return BuiltinCollation.key(locale, text);
        };
        let mut key = Vec::new();
        let Ok(()) = collator.write_sort_key_to(text.trim(), &mut key);
        key.into()
    }
}

/// Sorts words from here on by [`CldrCollation`] instead of the order built into `telar`, which knows the languages that take their accented letters as the plain ones and not, among others, Swedish, Czech or Chinese.
///
/// It is a call of its own rather than a part of [`install`](crate::install) for what it weighs: some 330 KB of a compressed browser build, most of it the order of Chinese characters. Process-wide, and called where `install` is.
pub fn install_collation() {
    set_collation(&CldrCollation);
}

#[cfg(test)]
#[path = "collation.test.rs"]
mod tests;
