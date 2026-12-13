use super::*;

fn parts(date: LocalDate) -> (i32, u8, u8) {
    (date.year(), date.month(), date.day())
}

#[test]
fn a_real_day_reads_back_as_given() {
    let date = LocalDate::new(2024, 3, 15).expect("March 15 exists");
    assert_eq!(parts(date), (2024, 3, 15));
}

#[test]
fn a_month_outside_the_year_is_refused() {
    assert_eq!(LocalDate::new(2024, 0, 1), None);
    assert_eq!(LocalDate::new(2024, 13, 1), None);
}

#[test]
fn a_day_outside_its_month_is_refused() {
    assert_eq!(LocalDate::new(2024, 1, 0), None);
    assert!(LocalDate::new(2024, 1, 31).is_some());
    assert_eq!(LocalDate::new(2024, 1, 32), None);
    assert!(LocalDate::new(2024, 4, 30).is_some());
    assert_eq!(LocalDate::new(2024, 4, 31), None);
}

#[test]
fn february_29_exists_only_in_a_leap_year() {
    assert!(LocalDate::new(2024, 2, 29).is_some());
    assert_eq!(LocalDate::new(2023, 2, 29), None);
    assert_eq!(LocalDate::new(1900, 2, 29), None);
    assert!(LocalDate::new(2000, 2, 29).is_some());
    assert!(LocalDate::new(0, 2, 29).is_some());
    assert!(LocalDate::new(-4, 2, 29).is_some());
    assert_eq!(LocalDate::new(-100, 2, 29), None);
    assert_eq!(LocalDate::new(2024, 2, 30), None);
}

#[test]
fn dates_order_from_earliest_to_latest() {
    let date = |year, month, day| LocalDate::new(year, month, day).expect("a real day");
    assert!(date(2023, 12, 31) < date(2024, 1, 1));
    assert!(date(2024, 1, 31) < date(2024, 2, 1));
    assert!(date(2024, 2, 1) < date(2024, 2, 2));
}
