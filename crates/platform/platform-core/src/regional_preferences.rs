//! How a person writes dates, times and numbers, said apart from the language they read.

use std::fmt;
use std::str::FromStr;

use icu_locale_core::Locale;
use icu_locale_core::extensions::unicode::{Key, Keywords, Value, key};
pub use icu_locale_core::preferences::extensions::unicode::keywords::{
    CalendarAlgorithm, FirstDay, HijriCalendarAlgorithm, HourCycle,
};

const CALENDAR: Key = key!("ca");
const FIRST_DAY: Key = key!("fw");
const HOUR_CYCLE: Key = key!("hc");
const DIGITS: Key = key!("nu");

/// The regional preferences a person set, or an application set for them: the day a week starts on, the hours a clock counts, the calendar dates are counted in and the digits numbers are written with. A field left `None` follows the active locale.
///
/// Written, they are the `-u-` extension a BCP 47 tag carries them in, without the `u`: `ca-persian-fw-sat-hc-h23-nu-arabext`, and nothing at all while every field follows the locale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RegionalPreferences {
    /// The day a week starts on.
    pub first_day: Option<FirstDay>,
    /// The hours a clock counts, twelve or twenty-four: [`HourCycle::Clock12`] and [`HourCycle::Clock24`] leave the locale how it numbers them.
    pub hour_cycle: Option<HourCycle>,
    /// The calendar dates are counted in.
    pub calendar: Option<CalendarAlgorithm>,
    /// The digits numbers are written with.
    pub digits: Option<Digits>,
}

impl RegionalPreferences {
    /// These preferences, with each one left unset taken from `fallback`.
    pub fn or(self, fallback: Self) -> Self {
        Self {
            first_day: self.first_day.or(fallback.first_day),
            hour_cycle: self.hour_cycle.or(fallback.hour_cycle),
            calendar: self.calendar.or(fallback.calendar),
            digits: self.digits.or(fallback.digits),
        }
    }

    /// These preferences, leaving out each one that says what `usual` does: what a person set apart from what the system would have used anyway.
    pub fn apart_from(self, usual: Self) -> Self {
        Self {
            first_day: self.first_day.filter(|day| usual.first_day != Some(*day)),
            hour_cycle: self
                .hour_cycle
                .filter(|cycle| usual.hour_cycle != Some(*cycle)),
            calendar: self
                .calendar
                .filter(|calendar| usual.calendar != Some(*calendar)),
            digits: self.digits.filter(|digits| usual.digits != Some(*digits)),
        }
    }

    /// The preferences a platform's locale tag carries in its `-u-` extension (`en-US-u-fw-mon-hc-h23`), which a [`LocaleTag`](crate::LocaleTag) leaves out, since it names a language alone. A value none of these preferences has is left out with a warning naming the tag.
    pub fn of_platform_tag(tag: &str) -> Self {
        let Ok(locale) = Locale::try_from_str(&tag.replace('_', "-")) else {
            return Self::default();
        };
        let mut preferences = Self::default();
        for (key, value) in locale.extensions.unicode.keywords.iter() {
            if preferences.set(key, value) == Err(Unread::Value) {
                tracing::warn!(
                    "the platform's locale `{tag}` prefers `{key}-{value}`, which is no such preference, so the locale decides it"
                );
            }
        }
        preferences
    }

    /// The same preferences as the keywords of a locale's `-u-` extension, for the Unicode libraries that apply them.
    pub fn keywords(&self) -> Keywords {
        let entries = [
            (CALENDAR, self.calendar.map(Value::from)),
            (FIRST_DAY, self.first_day.map(Value::from)),
            (HOUR_CYCLE, self.hour_cycle.map(Value::from)),
            (DIGITS, self.digits.map(Digits::keyword)),
        ];
        entries
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?)))
            .collect()
    }

    fn set(&mut self, key: &Key, value: &Value) -> Result<(), Unread> {
        fn read<T>(value: Result<T, impl Sized>) -> Result<Option<T>, Unread> {
            value.map(Some).map_err(|_| Unread::Value)
        }
        match *key {
            CALENDAR => self.calendar = read(CalendarAlgorithm::try_from(value))?,
            FIRST_DAY => self.first_day = read(FirstDay::try_from(value))?,
            HOUR_CYCLE => self.hour_cycle = read(HourCycle::try_from(value))?,
            DIGITS => self.digits = read(Digits::of_keyword(value).ok_or(()))?,
            _ => return Err(Unread::Key),
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Unread {
    Key,
    Value,
}

impl fmt::Display for RegionalPreferences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.keywords(), f)
    }
}

/// Text that spells no [`RegionalPreferences`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` spells no regional preferences, expected keywords such as `ca-persian-fw-sat-hc-h23-nu-latn`"
)]
pub struct UnknownRegionalPreferences(pub String);

impl FromStr for RegionalPreferences {
    type Err = UnknownRegionalPreferences;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut preferences = Self::default();
        if text.is_empty() {
            return Ok(preferences);
        }
        let unknown = || UnknownRegionalPreferences(text.to_string());
        // Parsed inside a whole tag, since keywords parsed alone stop at the first word that is none and say nothing of the rest.
        let mut tag = Locale::try_from_str(&format!("und-u-{text}")).map_err(|_| unknown())?;
        let extension = std::mem::take(&mut tag.extensions.unicode);
        if tag != Locale::UNKNOWN || !extension.attributes.is_empty() {
            return Err(unknown());
        }
        for (key, value) in extension.keywords.iter() {
            preferences.set(key, value).map_err(|_| unknown())?;
        }
        Ok(preferences)
    }
}

impl serde::Serialize for RegionalPreferences {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for RegionalPreferences {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// A set of ten digits numbers are written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Digits {
    /// 𞥐𞥑𞥒
    Adlam,
    /// ٠١٢, as Arabic is written in Egypt and east of it.
    Arabic,
    /// ۰۱۲, as Persian and Urdu are written.
    ExtendedArabic,
    /// ০১২
    Bengali,
    /// 𑄶𑄷𑄸
    Chakma,
    /// ०१२
    Devanagari,
    /// ૦૧૨
    Gujarati,
    /// ੦੧੨
    Gurmukhi,
    /// 〇一二, a digit for each place.
    HanDecimal,
    /// ០១២
    Khmer,
    /// ೦೧೨
    Kannada,
    /// ໐໑໒
    Lao,
    /// 012
    Latin,
    /// ൦൧൨
    Malayalam,
    /// ၀၁၂
    Myanmar,
    /// ߀߁߂
    Nko,
    /// ᱐᱑᱒
    OlChiki,
    /// ୦୧୨
    Odia,
    /// ௦௧௨
    Tamil,
    /// ౦౧౨
    Telugu,
    /// ๐๑๒
    Thai,
    /// ༠༡༢
    Tibetan,
    /// ꘠꘡꘢
    Vai,
}

impl Digits {
    /// Every set of digits.
    pub const ALL: [Digits; 23] = [
        Digits::Adlam,
        Digits::Arabic,
        Digits::ExtendedArabic,
        Digits::Bengali,
        Digits::Chakma,
        Digits::Devanagari,
        Digits::Gujarati,
        Digits::Gurmukhi,
        Digits::HanDecimal,
        Digits::Khmer,
        Digits::Kannada,
        Digits::Lao,
        Digits::Latin,
        Digits::Malayalam,
        Digits::Myanmar,
        Digits::Nko,
        Digits::OlChiki,
        Digits::Odia,
        Digits::Tamil,
        Digits::Telugu,
        Digits::Thai,
        Digits::Tibetan,
        Digits::Vai,
    ];

    /// The word a locale's `-u-nu-` names the digits by: `latn`.
    pub fn as_str(self) -> &'static str {
        match self {
            Digits::Adlam => "adlm",
            Digits::Arabic => "arab",
            Digits::ExtendedArabic => "arabext",
            Digits::Bengali => "beng",
            Digits::Chakma => "cakm",
            Digits::Devanagari => "deva",
            Digits::Gujarati => "gujr",
            Digits::Gurmukhi => "guru",
            Digits::HanDecimal => "hanidec",
            Digits::Khmer => "khmr",
            Digits::Kannada => "knda",
            Digits::Lao => "laoo",
            Digits::Latin => "latn",
            Digits::Malayalam => "mlym",
            Digits::Myanmar => "mymr",
            Digits::Nko => "nkoo",
            Digits::OlChiki => "olck",
            Digits::Odia => "orya",
            Digits::Tamil => "tamldec",
            Digits::Telugu => "telu",
            Digits::Thai => "thai",
            Digits::Tibetan => "tibt",
            Digits::Vai => "vaii",
        }
    }

    /// The digit for nothing, the first of the ten.
    pub fn zero(self) -> char {
        match self {
            Digits::Adlam => '\u{1e950}',
            Digits::Arabic => '\u{660}',
            Digits::ExtendedArabic => '\u{6f0}',
            Digits::Bengali => '\u{9e6}',
            Digits::Chakma => '\u{11136}',
            Digits::Devanagari => '\u{966}',
            Digits::Gujarati => '\u{ae6}',
            Digits::Gurmukhi => '\u{a66}',
            Digits::HanDecimal => '\u{3007}',
            Digits::Khmer => '\u{17e0}',
            Digits::Kannada => '\u{ce6}',
            Digits::Lao => '\u{ed0}',
            Digits::Latin => '0',
            Digits::Malayalam => '\u{d66}',
            Digits::Myanmar => '\u{1040}',
            Digits::Nko => '\u{7c0}',
            Digits::OlChiki => '\u{1c50}',
            Digits::Odia => '\u{b66}',
            Digits::Tamil => '\u{be6}',
            Digits::Telugu => '\u{c66}',
            Digits::Thai => '\u{e50}',
            Digits::Tibetan => '\u{f20}',
            Digits::Vai => '\u{a620}',
        }
    }

    fn keyword(self) -> Value {
        Value::try_from_str(self.as_str()).expect("the word of a set of digits is a subtag")
    }

    fn of_keyword(value: &Value) -> Option<Self> {
        let word = value.as_single_subtag()?;
        Self::ALL
            .into_iter()
            .find(|digits| digits.as_str() == word.as_str())
    }
}

#[cfg(test)]
#[path = "regional_preferences.test.rs"]
mod tests;
