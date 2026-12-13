[logic]
use crate::DateRange;
use std::rc::Rc;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};
use telar_i18n::{CalendarAlgorithm, Date, Iso};

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).expect("a real date")
}

fn weekend(date: Date<Iso>) -> bool {
    matches!(date.weekday() as u8, 6 | 7)
}

[previews "Controls/Date picker" layout:centered]
The days of a month laid out in weeks, counted, named and laid out the way the active locale does, picked a day at a time or as a range. The arrows walk the days, Page Up and Page Down turn the months, with Shift the years, and a press, Enter or Space picks a day.

[preview "Default" args(picked:Some(day(3, 15))) values(size:ControlSize::Regular) tags:[stateful] matrix:(mode size)]
date_picker label:"Delivery date" value:picked size:size on_select:(|_| {})

[play]
let friday = by_role(Role::GridCell).named("Friday, March 15, 2024");
canvas.expect(by_role(Role::Grid).named("March 2024"))?;
canvas.expect_toggled(friday.clone(), true)?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(friday.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(by_role(Role::GridCell).named("Friday, March 22, 2024"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(
    by_role(Role::GridCell).named("Friday, March 22, 2024"),
    true,
)?;
canvas.expect_action("on_select", 1)?;
canvas.press(Key::Named(NamedKey::PageDown))?;
canvas.expect(by_role(Role::Grid).named("April 2024"))?;
canvas.expect_focused(by_role(Role::GridCell).named("Monday, April 22, 2024"))?;
canvas.click(by_role(Role::Button).named("Previous month"))?;
canvas.expect(by_role(Role::Grid).named("March 2024"))?;
canvas.click(by_role(Role::Button).named("March 2024"))?;
canvas.expect_toggled(by_role(Role::GridCell).named("March"), true)?;
canvas.click(by_role(Role::Button).named("2024"))?;
canvas.click(by_role(Role::GridCell).named("2019"))?;
canvas.click(by_role(Role::GridCell).named("July"))?;
canvas.expect(by_role(Role::Grid).named("July 2019"))?;
canvas.expect_focused(by_role(Role::GridCell).named("Monday, July 22, 2019"))?;

[preview "Right to left" args(picked:Some(day(3, 15))) tags:[stateful] matrix:(mode dir)]
date_picker label:"Delivery date" value:picked

[preview "A range" args(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:themes]
date_picker label:"Stay" range:stay

[play]
canvas.expect(by_role(Role::Grid).named("March 2024"))?;
canvas.expect_toggled(
    by_role(Role::GridCell).named("Monday, March 11, 2024"),
    true,
)?;
canvas.click(by_role(Role::Button).named("Next month"))?;
canvas.click(by_role(Role::GridCell).named("Wednesday, April 3, 2024"))?;
canvas.click(by_role(Role::Button).named("Previous month"))?;
canvas.expect_toggled(
    by_role(Role::GridCell).named("Monday, March 11, 2024"),
    false,
)?;
canvas.click(by_role(Role::GridCell).named("Monday, March 25, 2024"))?;
canvas.expect_toggled(
    by_role(Role::GridCell).named("Monday, March 25, 2024"),
    true,
)?;
canvas.click(by_role(Role::Button).named("Next month"))?;
canvas.expect_toggled(
    by_role(Role::GridCell).named("Wednesday, April 3, 2024"),
    true,
)?;

[preview "Several months" args(stay:Some(DateRange::new(day(3, 25), day(4, 3)))) tags:[stateful] matrix:themes]
date_picker label:"Stay" range:stay months:3

[play]
canvas.expect(by_role(Role::Grid).named("March 2024"))?;
canvas.expect(by_role(Role::Grid).named("May 2024"))?;
canvas.expect(by_role(Role::Button).named("March 2024 \u{2013} May 2024"))?;

[preview "Limits and booked days" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Appointment" value:picked min:(day(3, 4)) max:(day(4, 26)) unavailable:(Rc::new(weekend) as Rc<dyn Fn(Date<Iso>) -> bool>)

[play]
canvas.expect_disabled(by_role(Role::GridCell).named("Sunday, March 3, 2024"), true)?;
canvas.expect_disabled(
    by_role(Role::GridCell).named("Saturday, March 16, 2024"),
    true,
)?;
canvas.expect_toggled(
    by_role(Role::GridCell).named("Friday, March 15, 2024"),
    true,
)?;

[preview "Week numbers" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Delivery date" value:picked week_numbers

[preview "Persian calendar" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Delivery date" value:picked calendar:CalendarAlgorithm::Persian

[preview "Locales" args(picked:Some(day(3, 15))) tags:[stateful] matrix:(locale:[en es de ja fa ar-EG])]
date_picker label:"Delivery date" value:picked

[preview "Disabled" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Delivery date" value:picked disabled:true

[play]
canvas.expect_disabled(
    by_role(Role::GridCell).named("Friday, March 15, 2024"),
    true,
)?;
