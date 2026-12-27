use platform_core::{ColorScheme, FirstDay, HourCycle, SystemPreferences, TextScale};

use super::*;

#[test]
fn color_scheme_follows_the_portal_spec() {
    assert_eq!(
        AppearanceSetting::parse("color-scheme", 1),
        Some(AppearanceSetting::ColorScheme(Some(ColorScheme::Dark)))
    );
    assert_eq!(
        AppearanceSetting::parse("color-scheme", 2),
        Some(AppearanceSetting::ColorScheme(Some(ColorScheme::Light)))
    );
}

#[test]
fn no_color_preference_is_unknown_not_light() {
    assert_eq!(
        AppearanceSetting::parse("color-scheme", 0),
        Some(AppearanceSetting::ColorScheme(None))
    );
}

#[test]
fn contrast_and_motion_are_flags_where_zero_is_a_real_no() {
    assert_eq!(
        AppearanceSetting::parse("contrast", 1),
        Some(AppearanceSetting::HighContrast(Some(true)))
    );
    assert_eq!(
        AppearanceSetting::parse("contrast", 0),
        Some(AppearanceSetting::HighContrast(Some(false)))
    );
    assert_eq!(
        AppearanceSetting::parse("reduced-motion", 1),
        Some(AppearanceSetting::ReducedMotion(Some(true)))
    );
    assert_eq!(
        AppearanceSetting::parse("reduced-motion", 0),
        Some(AppearanceSetting::ReducedMotion(Some(false)))
    );
}

#[test]
fn a_value_outside_the_spec_is_unknown() {
    assert_eq!(
        AppearanceSetting::parse("color-scheme", 7),
        Some(AppearanceSetting::ColorScheme(None))
    );
    assert_eq!(
        AppearanceSetting::parse("contrast", 2),
        Some(AppearanceSetting::HighContrast(None))
    );
}

#[test]
fn keys_outside_the_model_are_ignored() {
    assert_eq!(AppearanceSetting::parse("accent-color", 1), None);
    assert_eq!(AppearanceSetting::parse("", 1), None);
}

#[test]
fn a_change_signal_updates_only_its_own_field() {
    let mut preferences = SystemPreferences {
        color_scheme: Some(ColorScheme::Light),
        high_contrast: Some(false),
        reduced_motion: Some(false),
        ..SystemPreferences::default()
    };
    AppearanceSetting::parse("reduced-motion", 1)
        .unwrap()
        .apply(&mut preferences);
    assert_eq!(preferences.color_scheme, Some(ColorScheme::Light));
    assert_eq!(preferences.high_contrast, Some(false));
    assert_eq!(preferences.reduced_motion, Some(true));
}

#[test]
fn a_text_scaling_factor_that_is_no_scale_leaves_text_at_its_designed_size() {
    assert_eq!(
        AppearanceSetting::text_scaling_factor(1.5),
        AppearanceSetting::TextScale(TextScale::new(1.5).expect("a scale above zero"))
    );
    assert_eq!(
        AppearanceSetting::text_scaling_factor(0.0),
        AppearanceSetting::TextScale(TextScale::UNSCALED)
    );
}

#[test]
fn a_week_start_left_at_its_default_says_no_day() {
    assert_eq!(
        AppearanceSetting::week_start_day("saturday"),
        AppearanceSetting::FirstDay(Some(FirstDay::Sat))
    );
    assert_eq!(
        AppearanceSetting::week_start_day("default"),
        AppearanceSetting::FirstDay(None)
    );
}

#[test]
fn the_clock_of_the_panel_counts_twelve_hours_or_twenty_four() {
    assert_eq!(
        AppearanceSetting::clock_format("12h"),
        AppearanceSetting::HourCycle(Some(HourCycle::Clock12))
    );
    assert_eq!(
        AppearanceSetting::clock_format("24h"),
        AppearanceSetting::HourCycle(Some(HourCycle::Clock24))
    );
    assert_eq!(
        AppearanceSetting::clock_format("decimal"),
        AppearanceSetting::HourCycle(None)
    );
}
