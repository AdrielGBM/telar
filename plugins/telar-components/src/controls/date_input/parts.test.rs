use telar::set_locale;

use super::*;

fn english() -> Calendar {
    set_locale("en".parse().unwrap());
    Calendar::current(None)
}

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).unwrap()
}

#[test]
fn the_parts_make_a_date_once_all_are_typed_and_the_calendar_has_it() {
    let calendar = english();
    let parts = Parts::new();
    assert_eq!(parts.typed(&calendar), Typed::Nothing);
    parts.draft(DateField::Month).set("02".into());
    assert_eq!(parts.typed(&calendar), Typed::Partly);
    parts.draft(DateField::Day).set("30".into());
    parts.draft(DateField::Year).set("2024".into());
    assert_eq!(parts.typed(&calendar), Typed::NoSuchDate);
    parts.draft(DateField::Day).set("٢٩".into());
    assert_eq!(parts.typed(&calendar), Typed::Date(day(2, 29)));
}

#[test]
fn a_day_steps_round_the_month_typed_and_an_empty_part_starts_from_the_day_around() {
    let calendar = english();
    let parts = Parts::new();
    parts.write(&calendar, Some(day(2, 29)));
    assert!(parts.step(&calendar, DateField::Day, 1, day(1, 1)));
    assert_eq!(parts.draft(DateField::Day).get(), "01");
    assert!(parts.step(&calendar, DateField::Day, -1, day(1, 1)));
    assert_eq!(parts.draft(DateField::Day).get(), "29");
    let empty = Parts::new();
    assert!(empty.step(&calendar, DateField::Month, 1, day(7, 4)));
    assert_eq!(empty.draft(DateField::Month).get(), "07");
}

#[test]
fn a_part_moves_on_once_no_digit_more_could_fit() {
    let months = 1..=12;
    assert!(!says_all(DateField::Month.digits(), "1", &months));
    assert!(says_all(DateField::Month.digits(), "4", &months));
    assert!(says_all(DateField::Month.digits(), "11", &months));
    assert!(!says_all(DateField::Year.digits(), "202", &YEARS));
    assert!(says_all(DateField::Year.digits(), "2024", &YEARS));
}

#[test]
fn the_parts_are_walked_in_the_order_the_locale_writes_them_and_on_into_the_next_date() {
    let calendar = english();
    let (first, last) = (Parts::new(), Parts::new());
    for (date, ids) in [(&first, [1, 2, 3]), (&last, [4, 5, 6])] {
        for (field, id) in [DateField::Month, DateField::Day, DateField::Year]
            .into_iter()
            .zip(ids)
        {
            date.held(field).set(Some(FocusId(id)));
        }
    }
    let dates = [first.clone(), last.clone()];
    let beside = |from: &Parts, field, by| Parts::beside(&calendar, &dates, from, field, by);
    assert_eq!(beside(&first, DateField::Month, 1), Some(FocusId(2)));
    assert_eq!(beside(&first, DateField::Year, 1), Some(FocusId(4)));
    assert_eq!(beside(&last, DateField::Month, -1), Some(FocusId(3)));
    assert_eq!(beside(&first, DateField::Month, -1), None);
}

#[test]
fn what_is_typed_is_unfinished_once_begun_until_every_part_of_every_date_holds_something() {
    let date = Typed::Date(day(3, 15));
    assert!(!Held::unfinished(&[Typed::Nothing]), "nothing begun");
    assert!(Held::unfinished(&[Typed::Partly]));
    assert!(!Held::unfinished(&[date]));
    assert!(
        !Held::unfinished(&[Typed::NoSuchDate]),
        "wrong, not unfinished"
    );
    assert!(!Held::unfinished(&[Typed::Nothing, Typed::Nothing]));
    assert!(
        Held::unfinished(&[date, Typed::Nothing]),
        "a range's last date left out"
    );
    assert!(Held::unfinished(&[Typed::Nothing, date]));
    assert!(!Held::unfinished(&[date, date]));
}
