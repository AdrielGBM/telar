//! The formats a desktop writes dates and times in, read for what the person set apart from their language.

use platform_core::{HourCycle, LocaleTag, RegionalPreferences};

/// What `set`, the formats in force, says that `usual`, those their own locale would have, does not. Where the formats are in the locale of another region than the language's, naming it was choosing its first day of the week and its clock, so those two count whole; the calendar and the digits go with a language, so they count only where changed by hand.
pub fn set_apart(
    set: RegionalPreferences,
    usual: RegionalPreferences,
    formats: Option<&LocaleTag>,
    language: Option<&LocaleTag>,
) -> RegionalPreferences {
    let changed = set.apart_from(usual);
    match (formats, language) {
        (Some(formats), Some(language)) if formats.region() != language.region() => {
            changed.or(RegionalPreferences {
                first_day: set.first_day,
                hour_cycle: set.hour_cycle,
                ..RegionalPreferences::default()
            })
        }
        _ => changed,
    }
}

/// The hours a time pattern such as `h:mm tt` counts, by the letter its hour is written with outside the text it quotes.
pub fn hour_cycle(pattern: &str) -> Option<HourCycle> {
    let mut quoted = false;
    pattern.chars().find_map(|letter| match letter {
        '\'' => {
            quoted = !quoted;
            None
        }
        'h' | 'K' if !quoted => Some(HourCycle::Clock12),
        'H' | 'k' if !quoted => Some(HourCycle::Clock24),
        _ => None,
    })
}

/// A macOS locale identifier (`es_CL@calendar=japanese;numbers=arab`) as the locale tag that says the same (`es-CL-u-ca-japanese-nu-arab`), its other keywords left out.
#[cfg(any(test, target_os = "macos"))]
pub fn tag_of_identifier(identifier: &str) -> String {
    let (locale, keywords) = identifier.split_once('@').unwrap_or((identifier, ""));
    let mut tag = locale.replace('_', "-");
    let mut extension = String::new();
    for (key, value) in keywords.split(';').filter_map(|word| word.split_once('=')) {
        let key = match key {
            "calendar" => "ca",
            "numbers" => "nu",
            _ => continue,
        };
        let value = match value {
            "gregorian" => "gregory",
            value => value,
        };
        extension.push_str(&format!("-{key}-{value}"));
    }
    if !extension.is_empty() {
        tag.push_str("-u");
        tag.push_str(&extension);
    }
    tag
}

#[cfg(test)]
#[path = "formats.test.rs"]
mod tests;
