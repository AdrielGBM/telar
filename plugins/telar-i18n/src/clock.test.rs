use telar::{set_locale, set_regional_preferences_override};

use super::*;

fn in_locale(locale: &str, cycle: Option<HourCycle>) -> Clock {
    set_locale(locale.parse().unwrap());
    Clock::current(cycle)
}

fn fields(clock: &Clock, seconds: bool) -> Vec<TimeField> {
    clock
        .layout(seconds)
        .iter()
        .filter_map(|piece| match piece {
            TimePiece::Field(field) => Some(*field),
            TimePiece::Between(_) => None,
        })
        .collect()
}

#[test]
fn a_time_is_laid_out_in_the_order_the_locale_writes_it() {
    use TimeField::{Hour, Minute, Period, Second};
    let cases = [
        ("en", vec![Hour, Minute, Period]),
        ("es", vec![Hour, Minute]),
        ("ko", vec![Period, Hour, Minute]),
    ];
    for (locale, order) in cases {
        assert_eq!(fields(&in_locale(locale, None), false), order, "{locale}");
    }
    assert_eq!(
        fields(&in_locale("de", None), true),
        vec![Hour, Minute, Second]
    );
    assert_eq!(
        in_locale("fr-CA", None).layout(false)[1],
        TimePiece::Between(" h ".into())
    );
}

#[test]
fn the_hours_are_those_the_locale_counts_unless_asked_otherwise() {
    assert_eq!(in_locale("en", None).hours(), 1..=12);
    assert_eq!(in_locale("es", None).hours(), 0..=23);
    assert_eq!(in_locale("en", Some(HourCycle::Clock24)).hours(), 0..=23);
    let twelve = in_locale("es", Some(HourCycle::Clock12));
    assert!(twelve.is_twelve_hour());
    assert!(fields(&twelve, false).contains(&TimeField::Period));
    assert_eq!(in_locale("ja", Some(HourCycle::H11)).hours(), 0..=11);
}

#[test]
fn an_hour_of_the_day_is_written_on_the_clock_and_read_back() {
    let twelve = in_locale("en", None);
    assert_eq!(
        [0, 9, 12, 23].map(|hour| twelve.written_hour(hour)),
        [12, 9, 12, 11]
    );
    assert_eq!(twelve.hour(12, false), Some(0));
    assert_eq!(twelve.hour(12, true), Some(12));
    assert_eq!(twelve.hour(4, true), Some(16));
    assert_eq!(twelve.hour(0, false), None);
    let eleven = in_locale("ja", Some(HourCycle::H11));
    assert_eq!(eleven.written_hour(12), 0);
    assert_eq!(eleven.hour(0, true), Some(12));
    let day = in_locale("es", None);
    assert_eq!(day.written_hour(16), 16);
    assert_eq!(day.hour(16, true), Some(16));
    assert_eq!(day.hour(24, false), None);
}

#[test]
fn the_halves_of_the_day_are_named_and_typed_as_the_locale_writes_them() {
    let english = in_locale("en", None);
    assert_eq!(
        [english.period_name(false), english.period_name(true)],
        ["AM", "PM"]
    );
    assert_eq!(english.period_typed('p'), Some(true));
    assert_eq!(english.period_typed('A'), Some(false));
    assert_eq!(english.period_typed('x'), None);
    let arabic = in_locale("ar", None);
    assert_eq!(arabic.period_typed('م'), Some(true));
    assert_eq!(arabic.period_typed('ص'), Some(false));
    let korean = in_locale("ko", None);
    assert_eq!(korean.period_name(true), "오후");
    assert_eq!(korean.period_typed('p'), Some(true));
}

#[test]
fn a_time_is_named_as_the_locale_writes_it() {
    let time = Time::try_new(16, 5, 9, 0).unwrap();
    assert_eq!(
        in_locale("en", None).time_name(time, false),
        "4:05\u{202f}PM"
    );
    assert_eq!(in_locale("de", None).time_name(time, true), "16:05:09");
}

#[test]
fn the_hours_and_digits_are_those_preferred_over_the_locale_s_and_a_cycle_asked_for_wins() {
    set_regional_preferences_override("hc-c24-nu-deva".parse().unwrap());
    let clock = in_locale("en", None);
    assert_eq!(clock.hours(), 0..=23);
    assert_eq!(clock.number(16), "१६");
    assert_eq!(in_locale("en", Some(HourCycle::Clock12)).hours(), 1..=12);

    set_regional_preferences_override("hc-c12".parse().unwrap());
    assert_eq!(in_locale("es", None).hours(), 1..=12);
    set_regional_preferences_override(Default::default());
}
