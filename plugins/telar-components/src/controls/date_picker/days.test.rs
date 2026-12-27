use telar::set_locale;

use super::*;

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).unwrap()
}

fn english() -> Calendar {
    set_locale("en".parse().unwrap());
    Calendar::current(None)
}

#[test]
fn a_range_runs_from_whichever_day_comes_first() {
    let range = DateRange::new(day(3, 15), day(3, 11));
    assert_eq!((range.start(), range.end()), (day(3, 11), day(3, 15)));
    assert!(range.contains(day(3, 13)));
    assert!(!range.contains(day(3, 16)));
}

#[test]
fn a_month_is_laid_out_from_the_start_of_the_week_of_its_first_day() {
    let calendar = english();
    let march = Shown::from(&calendar, day(3, 15)).months(&calendar, 1)[0];
    let weeks = march.weeks(&calendar);
    assert_eq!(weeks.len(), 6);
    assert_eq!(
        weeks[0][0],
        (day(2, 25), false),
        "the Sunday before Friday, March 1"
    );
    assert_eq!(weeks[0][5], (day(3, 1), true));
    assert!(march.holds(&calendar, day(3, 31)));
    assert!(!march.holds(&calendar, day(2, 25)));
    assert_eq!(march.spare_weeks(&calendar), 0);
}

#[test]
fn a_month_of_fewer_weeks_leaves_the_height_of_the_rest_blank() {
    let calendar = english();
    let april = Shown::from(&calendar, day(4, 15)).months(&calendar, 1)[0];
    let weeks = april.weeks(&calendar);
    assert_eq!(weeks.len(), 5);
    assert!(weeks[4].contains(&(day(4, 30), true)));
    assert_eq!(april.spare_weeks(&calendar), 1);
}

#[test]
fn revealing_a_day_turns_the_months_shown_as_little_as_it_takes() {
    let calendar = english();
    let mut shown = Shown::from(&calendar, day(3, 15));
    shown.reveal(&calendar, day(4, 2), 2);
    assert_eq!(
        shown.first(),
        day(3, 1),
        "April is already the second month shown"
    );
    shown.reveal(&calendar, day(5, 2), 2);
    assert_eq!(
        shown.first(),
        day(4, 1),
        "May comes in as the last month shown"
    );
    shown.reveal(&calendar, day(2, 2), 2);
    assert_eq!(shown.first(), day(2, 1), "February comes in as the first");
}

#[test]
fn the_months_are_laid_out_three_to_a_row_and_the_years_twelve_at_a_time() {
    let calendar = english();
    let months = Periods::Months.rows(&calendar, day(7, 20));
    assert_eq!(months.len(), 4);
    assert_eq!(months[0], [day(1, 1), day(2, 1), day(3, 1)]);
    let years = Periods::Years.rows(&calendar, day(7, 20)).concat();
    assert_eq!(years.len(), 12);
    assert_eq!(calendar.year(years[0]), 2016);
    assert_eq!(
        Periods::Years.title(&calendar, day(7, 20)),
        "2016 \u{2013} 2027"
    );
}

#[test]
fn the_keys_walk_the_months_by_rows_of_three() {
    let calendar = english();
    let walk = |at, step| calendar.step(at, Periods::Months.step(&calendar, at, step));
    assert_eq!(walk(day(5, 1), GridStep::Down), Some(day(8, 1)));
    assert_eq!(walk(day(5, 1), GridStep::RowStart), Some(day(4, 1)));
    assert_eq!(walk(day(5, 1), GridStep::RowEnd), Some(day(6, 1)));
    assert_eq!(
        walk(day(5, 1), GridStep::PageForward),
        Date::try_new_iso(2025, 5, 1).ok()
    );
}
