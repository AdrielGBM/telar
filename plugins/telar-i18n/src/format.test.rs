use telar::backend::set_system_preferences;
use telar::{
    LocaleTag, Reactive, SystemPreferences, set_locale, set_regional_preferences_override,
};

use super::*;
use crate::FloatPrecision;

fn ides_of_march() -> Date<Iso> {
    Date::try_new_iso(2024, 3, 15).unwrap()
}

#[test]
fn numbers_take_the_active_locale_separators_and_digits() {
    let cases = [
        ("en", "1,234,567", "-1,234.50"),
        ("de", "1.234.567", "-1.234,50"),
        ("hi", "12,34,567", "-1,234.50"),
        ("ar-EG", "١٬٢٣٤٬٥٦٧", "\u{61c}-١٬٢٣٤٫٥٠"),
    ];
    for (locale, integer, decimal) in cases {
        set_locale(tag(locale));
        assert_eq!(format_number(1_234_567), integer, "{locale}");
        assert_eq!(
            format_number(Decimal::try_from_str("-1234.50").unwrap()),
            decimal,
            "{locale}"
        );
    }
}

#[test]
fn a_float_formats_at_the_precision_it_was_converted_with() {
    set_locale(tag("de"));
    let tenth = Decimal::try_from_f64(0.1, FloatPrecision::RoundTrip).unwrap();
    assert_eq!(format_number(tenth), "0,1");
}

#[test]
fn dates_take_the_active_locale_pattern_at_each_length() {
    let cases = [
        ("en", ["3/15/24", "Mar 15, 2024", "March 15, 2024"]),
        ("de", ["15.03.24", "15.03.2024", "15. März 2024"]),
        ("es", ["15/3/24", "15 mar 2024", "15 de marzo de 2024"]),
    ];
    for (locale, expected) in cases {
        set_locale(tag(locale));
        for (length, want) in [Length::Short, Length::Medium, Length::Long]
            .into_iter()
            .zip(expected)
        {
            assert_eq!(
                format_date(ides_of_march(), length),
                want,
                "{locale} {length:?}"
            );
        }
    }
}

#[test]
fn a_date_is_written_in_the_calendar_the_locale_prefers() {
    set_locale(tag("fa"));
    assert_eq!(format_date(ides_of_march(), Length::Long), "۲۵ اسفند ۱۴۰۲");
    set_locale(tag("th"));
    assert!(format_date(ides_of_march(), Length::Long).contains("2567"));
}

#[test]
fn a_tag_written_with_an_underscore_resolves_like_one_with_a_dash() {
    set_locale(tag("ru_RU"));
    assert_eq!(
        format_date(ides_of_march(), Length::Long),
        "15 марта 2024\u{202f}г."
    );
}

#[test]
fn a_locale_icu4x_has_no_data_for_formats_with_the_root_patterns() {
    set_locale(tag("zz"));
    assert_eq!(format_number(1_234_567), "1,234,567");
    assert_eq!(format_date(ides_of_march(), Length::Short), "2024-03-15");
}

#[test]
fn a_date_follows_what_the_system_says_and_then_what_the_app_does_live() {
    set_locale(tag("en"));
    let date: Reactive<String> = Reactive::follow(|| format_date(ides_of_march(), Length::Long));
    assert_eq!(date.get(), "March 15, 2024");
    set_system_preferences(SystemPreferences {
        regional: "ca-buddhist-nu-thai".parse().unwrap(),
        ..SystemPreferences::headless()
    });
    assert!(date.get().contains("๒๕๖๗"), "{}", date.get());
    set_regional_preferences_override("ca-gregory-nu-latn".parse().unwrap());
    assert_eq!(date.get(), "March 15, 2024");
    set_system_preferences(SystemPreferences::default());
    set_regional_preferences_override(Default::default());
}

#[test]
fn a_number_is_grouped_as_the_locale_does_in_the_digits_preferred() {
    set_locale(tag("de"));
    set_regional_preferences_override("nu-arab".parse().unwrap());
    assert_eq!(format_number(1_234_567), "١.٢٣٤.٥٦٧");
    set_regional_preferences_override(Default::default());
}

fn tag(text: &str) -> LocaleTag {
    LocaleTag::parse(text).unwrap()
}
