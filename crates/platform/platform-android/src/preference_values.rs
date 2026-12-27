//! What Android's answers mean, kept apart from the JNI that fetches them so it can be tested off-device.

use platform_core::{HourCycle, LocaleTag, PointerHover, RegionalPreferences};

/// `LocaleList.toLanguageTags()`: BCP 47 tags joined by commas, most preferred first.
pub(crate) fn split_language_tags(tags: &str) -> Vec<LocaleTag> {
    platform_core::platform_locales(
        tags.split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty() && *tag != "und"),
    )
}

/// What the first of `LocaleList.toLanguageTags()` carries beside its language, where the system's regional preferences are kept, under the clock set by itself: `time_12_24`, unset while it follows the locale.
pub(crate) fn regional_preferences(tags: &str, clock: Option<&str>) -> RegionalPreferences {
    let first = tags.split(',').next().unwrap_or_default().trim();
    RegionalPreferences {
        hour_cycle: match clock {
            Some("12") => Some(HourCycle::Clock12),
            Some("24") => Some(HourCycle::Clock24),
            _ => None,
        },
        ..RegionalPreferences::default()
    }
    .or(RegionalPreferences::of_platform_tag(first))
}

/// The one locale `AConfiguration` carries, for a device too old for `LocaleList`.
pub(crate) fn configuration_locale(
    language: Option<&str>,
    country: Option<&str>,
) -> Option<LocaleTag> {
    let language = language.filter(|l| !l.is_empty())?;
    let tag = match country.filter(|c| !c.is_empty()) {
        Some(country) => format!("{language}-{country}"),
        None => language.to_string(),
    };
    platform_core::platform_locales([tag]).pop()
}

/// "Remove animations" in the accessibility settings is `animator_duration_scale` set to 0; a slower or faster scale is a preference about speed, not a request for less motion.
pub(crate) fn animator_scale_reduces_motion(scale: f32) -> bool {
    scale == 0.0
}

/// A finger is the primary pointer wherever the device has a touch screen for one, mouse or not, so the pointer hovers only on a device without one that has a mouse attached; a remote's directional pad does not hover either.
pub fn pointer_hover(finger_touch: bool, mouse: bool) -> PointerHover {
    if mouse && !finger_touch {
        PointerHover::Available
    } else {
        PointerHover::Unavailable
    }
}

#[cfg(test)]
#[path = "preference_values.test.rs"]
mod tests;
