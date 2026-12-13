use telar::{LocaleTag, set_locale};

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
