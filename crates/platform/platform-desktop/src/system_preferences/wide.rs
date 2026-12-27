//! What Win32's strings mean: double-NUL-terminated lists, the setting area a `WM_SETTINGCHANGE` names, and the formats of a locale.

use platform_core::{
    CalendarAlgorithm, Digits, FirstDay, HijriCalendarAlgorithm, RegionalPreferences,
};

use super::formats::hour_cycle;

/// The strings in a `MULTI_SZ` buffer, stopping at the empty string that terminates it.
pub fn split_multi_sz(buffer: &[u16]) -> Vec<String> {
    buffer
        .split(|&unit| unit == 0)
        .take_while(|entry| !entry.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

const SPI_SETHIGHCONTRAST: u32 = 0x0043;
const SPI_SETCLIENTAREAANIMATION: u32 = 0x1043;

/// Whether a `WM_SETTINGCHANGE` area string is `intl`, which Windows broadcasts when the regional and language settings change.
fn names_locale_settings(area: &[u16]) -> bool {
    String::from_utf16_lossy(area).eq_ignore_ascii_case("intl")
}

/// Whether a `WM_SETTINGCHANGE` with this `wParam` action changes something the preferences carry: high contrast, client-area animation, or (by the area `area` reads, which is only fetched when the action does not decide it) the locale.
pub fn is_relevant_setting_change(action: u32, area: impl FnOnce() -> Vec<u16>) -> bool {
    matches!(action, SPI_SETCLIENTAREAANIMATION | SPI_SETHIGHCONTRAST)
        || names_locale_settings(&area())
}

/// The formats of a locale, as `GetLocaleInfoEx` answers each.
pub struct LocaleFormats {
    /// `LOCALE_IFIRSTDAYOFWEEK`: `0` for Monday through `6` for Sunday.
    pub first_day: String,
    /// `LOCALE_SSHORTTIME`: `h:mm tt`.
    pub short_time: String,
    /// `LOCALE_ICALENDARTYPE`: a `CAL_` number.
    pub calendar: String,
    /// `LOCALE_IDIGITSUBSTITUTION`: `1` for Latin digits, `2` for the native ones, `0` for whichever the text around them asks for.
    pub digit_substitution: String,
    /// `LOCALE_SNATIVEDIGITS`: the ten digits, from zero.
    pub native_digits: String,
}

impl LocaleFormats {
    /// What the formats say as regional preferences, leaving out a calendar and digits there is no name for.
    pub fn regional_preferences(&self) -> RegionalPreferences {
        RegionalPreferences {
            first_day: match self.first_day.as_str() {
                "0" => Some(FirstDay::Mon),
                "1" => Some(FirstDay::Tue),
                "2" => Some(FirstDay::Wed),
                "3" => Some(FirstDay::Thu),
                "4" => Some(FirstDay::Fri),
                "5" => Some(FirstDay::Sat),
                "6" => Some(FirstDay::Sun),
                _ => None,
            },
            hour_cycle: hour_cycle(&self.short_time),
            calendar: match self.calendar.as_str() {
                "1" | "2" | "9" | "10" | "11" | "12" => Some(CalendarAlgorithm::Gregory),
                "3" => Some(CalendarAlgorithm::Japanese),
                "4" => Some(CalendarAlgorithm::Roc),
                "6" => Some(CalendarAlgorithm::Hijri(Some(HijriCalendarAlgorithm::Tbla))),
                "7" => Some(CalendarAlgorithm::Buddhist),
                "8" => Some(CalendarAlgorithm::Hebrew),
                "22" => Some(CalendarAlgorithm::Persian),
                "23" => Some(CalendarAlgorithm::Hijri(Some(
                    HijriCalendarAlgorithm::Umalqura,
                ))),
                _ => None,
            },
            digits: match self.digit_substitution.as_str() {
                "1" => Some(Digits::Latin),
                "2" => {
                    let zero = self.native_digits.chars().next();
                    Digits::ALL
                        .into_iter()
                        .find(|digits| Some(digits.zero()) == zero)
                }
                _ => None,
            },
        }
    }
}

#[cfg(test)]
#[path = "wide.test.rs"]
mod tests;
