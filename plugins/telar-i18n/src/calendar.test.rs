use telar::{
    Digits, HijriCalendarAlgorithm, LocaleTag, RegionalPreferences, set_locale,
    set_regional_preferences_override,
};

use super::*;

fn tag(locale: &str) -> LocaleTag {
    locale.parse().unwrap()
}

fn iso(year: i32, month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(year, month, day).unwrap()
}

fn in_locale(locale: &str) -> Calendar {
    set_locale(tag(locale));
    Calendar::current(None)
}

#[test]
fn a_week_starts_on_the_day_the_locale_starts_it() {
    let friday = iso(2024, 3, 15);
    let cases = [("en", "S", 5), ("es", "L", 4), ("fa", "ش", 6)];
    for (locale, first, column) in cases {
        let calendar = in_locale(locale);
        assert_eq!(calendar.weekdays()[0].narrow(), first, "{locale}");
        assert_eq!(calendar.column(friday), column, "{locale}");
    }
    assert_eq!(in_locale("en").weekdays()[5].long(), "Friday");
}

#[test]
fn months_are_the_ones_the_locale_s_calendar_counts() {
    let calendar = in_locale("fa");
    let date = iso(2024, 3, 15);
    assert_eq!(calendar.day_of_month(date), 25);
    assert_eq!(calendar.days_in_month(date), 29);
    assert_eq!(calendar.month_start(date), iso(2024, 2, 20));
    assert_eq!(calendar.month_title(date), "۱۴۰۲ اسفند");
    let gregorian = Calendar::current(Some(CalendarAlgorithm::Gregory));
    assert_eq!(
        gregorian.day_of_month(date),
        15,
        "a calendar asked for wins over the locale's"
    );
}

#[test]
fn a_step_by_months_lands_on_the_last_day_of_a_shorter_month() {
    let calendar = in_locale("en");
    assert_eq!(
        calendar.step(iso(2024, 1, 31), DateStep::Months(1)),
        Some(iso(2024, 2, 29))
    );
    assert_eq!(
        calendar.step(iso(2024, 3, 15), DateStep::Days(-15)),
        Some(iso(2024, 2, 29))
    );
    assert_eq!(
        calendar.in_year(iso(2024, 2, 29), 2025),
        Some(iso(2025, 2, 28))
    );
    assert_eq!(
        calendar.in_month(iso(2024, 3, 31), 4),
        Some(iso(2024, 4, 30))
    );
    assert_eq!(calendar.in_month(iso(2024, 3, 31), 13), None);
}

#[test]
fn names_and_digits_follow_the_locale() {
    let date = iso(2024, 3, 15);
    let english = in_locale("en");
    assert_eq!(english.month_title(date), "March 2024");
    assert_eq!(english.full_date(date), "Friday, March 15, 2024");
    assert_eq!(english.date_name(date), "March 15, 2024");
    assert_eq!(in_locale("es").date_name(date), "15 de marzo de 2024");
    assert_eq!(english.month_name(date), "March");
    assert_eq!(english.number(15), "15");
    assert_eq!(in_locale("ar-SA").number(15), "١٥");
    assert_eq!(
        in_locale("es").full_date(date),
        "viernes, 15 de marzo de 2024"
    );
}

#[test]
fn a_row_is_the_week_holding_most_of_its_days() {
    let calendar = in_locale("en");
    assert_eq!(
        calendar.week_of_year(iso(2024, 3, 10)),
        11,
        "Sunday to Saturday"
    );
    assert_eq!(
        calendar.week_of_year(iso(2024, 3, 11)),
        11,
        "Monday to Sunday"
    );
    assert_eq!(
        calendar.week_of_year(iso(2024, 3, 9)),
        11,
        "Saturday to Friday"
    );
}

#[test]
fn the_weekend_is_the_locale_s() {
    let friday = iso(2024, 3, 15);
    assert!(!in_locale("en").is_weekend(friday));
    assert!(in_locale("fa").is_weekend(friday));
}

fn written(calendar: &Calendar) -> String {
    calendar
        .numeric_layout()
        .iter()
        .map(|piece| match piece {
            DatePiece::Field(DateField::Day) => "D".to_string(),
            DatePiece::Field(DateField::Month) => "M".to_string(),
            DatePiece::Field(DateField::Year) => "Y".to_string(),
            DatePiece::Between(between) => between.clone(),
        })
        .collect()
}

#[test]
fn a_date_in_numbers_is_laid_out_in_the_order_and_with_the_marks_the_locale_writes() {
    let cases = [
        ("en", "M/D/Y"),
        ("es", "D/M/Y"),
        ("de", "D.M.Y"),
        ("ja", "Y/M/D"),
        ("fa", "Y/M/D"),
    ];
    for (locale, layout) in cases {
        assert_eq!(written(&in_locale(locale)), layout, "{locale}");
    }
}

#[test]
fn a_part_is_written_in_the_locale_s_digits_padded_to_its_width() {
    assert_eq!(in_locale("en").padded_number(3, 2), "03");
    assert_eq!(in_locale("fa").padded_number(3, 2), "۰۳");
    assert_eq!(in_locale("en").padded_number(2024, 4), "2024");
}

#[test]
fn a_date_is_made_of_parts_counted_in_the_calendar_shown_and_only_one_it_has() {
    let english = in_locale("en");
    assert_eq!(english.date(2024, 2, 29), Some(iso(2024, 2, 29)));
    assert_eq!(english.date(2023, 2, 29), None);
    let persian = in_locale("fa");
    let nowruz = iso(2024, 3, 20);
    assert_eq!(persian.date(1403, 1, 1), Some(nowruz));
    assert_eq!(persian.field(nowruz, DateField::Year), 1403);
}

#[test]
fn a_date_in_numbers_reads_from_the_right_only_where_the_locale_marks_it_so() {
    assert_eq!(in_locale("en").numeric_reads(), Direction::Ltr);
    assert_eq!(in_locale("fa").numeric_reads(), Direction::Ltr);
    let arabic = in_locale("ar-EG");
    assert_eq!(arabic.numeric_reads(), Direction::Rtl);
    assert_eq!(written(&arabic), "D/M/Y");
}

fn preferring(words: &str) -> Calendar {
    set_regional_preferences_override(words.parse().unwrap());
    Calendar::current(None)
}

#[test]
fn a_week_starts_on_the_day_preferred_over_the_locale_s() {
    set_locale(tag("en"));
    let friday = iso(2024, 3, 15);
    let calendar = preferring("fw-mon");
    assert_eq!(calendar.weekdays()[0].long(), "Monday");
    assert_eq!(calendar.column(friday), 4);
    assert!(
        calendar.is_weekend(iso(2024, 3, 17)),
        "the weekend stays the locale's"
    );
    assert_eq!(in_locale("fa").weekdays()[0].narrow(), "د");
    set_locale(tag("en"));
    assert_eq!(preferring("").weekdays()[0].long(), "Sunday");
}

#[test]
fn dates_are_counted_in_the_calendar_preferred_and_one_asked_for_wins_over_it() {
    set_locale(tag("en"));
    let date = iso(2024, 3, 15);
    let persian = preferring("ca-persian");
    assert_eq!(persian.day_of_month(date), 25);
    assert_eq!(persian.year(date), 1402);
    let gregorian = Calendar::current(Some(CalendarAlgorithm::Gregory));
    assert_eq!(gregorian.month_title(date), "March 2024");
    set_regional_preferences_override(Default::default());
}

#[test]
fn every_calendar_a_person_can_prefer_lays_out_a_month() {
    set_locale(tag("en"));
    let hijri = [
        HijriCalendarAlgorithm::Umalqura,
        HijriCalendarAlgorithm::Tbla,
        HijriCalendarAlgorithm::Civil,
        HijriCalendarAlgorithm::Rgsa,
    ]
    .map(|kind| CalendarAlgorithm::Hijri(Some(kind)));
    let calendars = [
        CalendarAlgorithm::Buddhist,
        CalendarAlgorithm::Chinese,
        CalendarAlgorithm::Coptic,
        CalendarAlgorithm::Dangi,
        CalendarAlgorithm::Ethioaa,
        CalendarAlgorithm::Ethiopic,
        CalendarAlgorithm::Gregory,
        CalendarAlgorithm::Hebrew,
        CalendarAlgorithm::Indian,
        CalendarAlgorithm::Hijri(None),
        CalendarAlgorithm::Iso8601,
        CalendarAlgorithm::Japanese,
        CalendarAlgorithm::Persian,
        CalendarAlgorithm::Roc,
    ];
    let date = iso(2024, 3, 15);
    for algorithm in calendars.into_iter().chain(hijri) {
        set_regional_preferences_override(RegionalPreferences {
            calendar: Some(algorithm),
            ..RegionalPreferences::default()
        });
        let calendar = Calendar::current(None);
        let first = calendar.month_start(date);
        assert_eq!(calendar.day_of_month(first), 1, "{algorithm:?}");
        assert!(!calendar.month_title(date).is_empty(), "{algorithm:?}");
    }
    set_regional_preferences_override(Default::default());
}

#[test]
fn numbers_are_written_in_every_set_of_digits_a_person_can_prefer() {
    set_locale(tag("en"));
    for digits in Digits::ALL {
        set_regional_preferences_override(RegionalPreferences {
            digits: Some(digits),
            ..RegionalPreferences::default()
        });
        let calendar = Calendar::current(None);
        assert_eq!(calendar.number(0), digits.zero().to_string(), "{digits:?}");
    }
    set_regional_preferences_override(Default::default());
}
