use jiff::tz::Offset;

use super::*;

const MARCH_16_STARTS_THREE_HOURS_BEHIND_UTC: i64 = 1_710_558_000;

fn day_at(second: i64) -> LocalDay {
    let zone = TimeZone::fixed(Offset::constant(-3));
    let now = Timestamp::from_second(second)
        .expect("a second within range")
        .to_zoned_datetime(zone);
    LocalDay::at(now).expect("a day the calendar has")
}

#[test]
fn the_date_is_the_one_where_the_user_is_not_the_one_in_utc() {
    let late_evening = day_at(MARCH_16_STARTS_THREE_HOURS_BEHIND_UTC - 30 * 60);
    assert_eq!(late_evening.date(), LocalDate::new(2024, 3, 15).unwrap());
}

#[test]
fn the_date_turns_over_at_local_midnight() {
    let last_second = day_at(MARCH_16_STARTS_THREE_HOURS_BEHIND_UTC - 1);
    let first_second = day_at(MARCH_16_STARTS_THREE_HOURS_BEHIND_UTC);
    assert_eq!(last_second.date(), LocalDate::new(2024, 3, 15).unwrap());
    assert_eq!(first_second.date(), LocalDate::new(2024, 3, 16).unwrap());
}

#[test]
fn a_day_read_in_the_past_has_ended_and_wakes_its_loop_at_once() {
    let day = day_at(MARCH_16_STARTS_THREE_HOURS_BEHIND_UTC);
    assert!(day.has_ended());
    assert!(day.wake_at() <= Instant::now());
}
