//! The freedesktop `org.freedesktop.appearance` settings and what GNOME publishes beside them, as values rather than D-Bus variants.

use platform_core::{ColorScheme, FirstDay, HourCycle, SystemPreferences, TextScale};

/// One key the portal reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceSetting {
    ColorScheme(Option<ColorScheme>),
    HighContrast(Option<bool>),
    ReducedMotion(Option<bool>),
    TextScale(TextScale),
    FirstDay(Option<FirstDay>),
    HourCycle(Option<HourCycle>),
}

impl AppearanceSetting {
    /// Interprets `key` = `value`, or `None` for a key this model does not carry (`accent-color`, and whatever a later portal adds).
    ///
    /// `color-scheme` 0 is "no preference", which is not a vote for light, so it stays unknown. For `contrast` and `reduced-motion` 0 is the user not having asked, which is a real `false`. A value outside the spec is unknown rather than guessed at.
    pub fn parse(key: &str, value: u32) -> Option<Self> {
        match key {
            "color-scheme" => Some(Self::ColorScheme(match value {
                1 => Some(ColorScheme::Dark),
                2 => Some(ColorScheme::Light),
                _ => None,
            })),
            "contrast" => Some(Self::HighContrast(flag(value))),
            "reduced-motion" => Some(Self::ReducedMotion(flag(value))),
            _ => None,
        }
    }

    /// GNOME's `text-scaling-factor`, which its portal publishes in the interface namespace. A factor that is no scale at all leaves text at its designed size.
    pub fn text_scaling_factor(factor: f64) -> Self {
        Self::TextScale(TextScale::new(factor as f32).unwrap_or(TextScale::UNSCALED))
    }

    /// GNOME's `week-start-day`, whose `default` leaves the day to the locale times are written in.
    pub fn week_start_day(day: &str) -> Self {
        Self::FirstDay(match day {
            "monday" => Some(FirstDay::Mon),
            "tuesday" => Some(FirstDay::Tue),
            "wednesday" => Some(FirstDay::Wed),
            "thursday" => Some(FirstDay::Thu),
            "friday" => Some(FirstDay::Fri),
            "saturday" => Some(FirstDay::Sat),
            "sunday" => Some(FirstDay::Sun),
            _ => None,
        })
    }

    /// GNOME's `clock-format`, the hours the clock of its own panel counts.
    pub fn clock_format(format: &str) -> Self {
        Self::HourCycle(match format {
            "12h" => Some(HourCycle::Clock12),
            "24h" => Some(HourCycle::Clock24),
            _ => None,
        })
    }

    pub fn apply(self, preferences: &mut SystemPreferences) {
        match self {
            Self::ColorScheme(scheme) => preferences.color_scheme = scheme,
            Self::HighContrast(on) => preferences.high_contrast = on,
            Self::ReducedMotion(on) => preferences.reduced_motion = on,
            Self::TextScale(scale) => preferences.text_scale = scale,
            Self::FirstDay(day) => preferences.regional.first_day = day,
            Self::HourCycle(cycle) => preferences.regional.hour_cycle = cycle,
        }
    }
}

fn flag(value: u32) -> Option<bool> {
    match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

#[cfg(test)]
#[path = "appearance.test.rs"]
mod tests;
