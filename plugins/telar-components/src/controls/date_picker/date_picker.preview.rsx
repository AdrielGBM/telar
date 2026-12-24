[logic]
use crate::{DatePreset, DateRange, strings, today};
use std::rc::Rc;
use telar::preview::by_role;
use telar::{AnchorAlign, Key, NamedKey, Role};
use telar_i18n::{Calendar, CalendarAlgorithm, Date, DateStep, Iso, Length, format_date};

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).expect("a real date")
}

fn weekend(date: Date<Iso>) -> bool {
    matches!(date.weekday() as u8, 6 | 7)
}

fn presets() -> Vec<DatePreset> {
    let today = today().unwrap_or(day(3, 15));
    let calendar = Calendar::current(None);
    let back = |days: i32| calendar.step(today, DateStep::Days(-days)).unwrap_or(today);
    vec![
        DatePreset::day("Today", today),
        DatePreset::range("Last 7 days", DateRange::new(back(6), today)),
        DatePreset::range("Last 30 days", DateRange::new(back(29), today)),
    ]
}

[previews "Controls/Date picker" layout:centered]
The days of a month laid out in weeks, counted, named and laid out the way the active locale does, picked a day at a time or as a range. The arrows walk the days, Page Up and Page Down turn the months, with Shift the years, and a press, Enter or Space picks a day.

[preview "Default" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
date_picker label:"Date picker" value:picked size:regular on_change:(|_| {})

[play]
let calendar = canvas.within(|| Calendar::current(None));
let previous = canvas.within(|| strings::text(strings::PREVIOUS_MONTH));
let cell = |date: Date<Iso>| by_role(Role::GridCell).named(calendar.full_date(date));
let grid = |date: Date<Iso>| by_role(Role::Grid).named(calendar.month_title(date));
let july = Date::try_new_iso(2019, 7, 22).expect("a real date");
canvas.expect(grid(day(3, 15)))?;
canvas.expect_toggled(cell(day(3, 15)), true)?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(cell(day(3, 15)))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(cell(day(3, 22)))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(cell(day(3, 22)), true)?;
canvas.expect_action("on_change", 1)?;
canvas.press(Key::Named(NamedKey::PageDown))?;
canvas.expect(grid(day(4, 22)))?;
canvas.expect_focused(cell(day(4, 22)))?;
canvas.click(by_role(Role::Button).named(previous))?;
canvas.expect(grid(day(3, 22)))?;
canvas.click(by_role(Role::Button).named(calendar.month_title(day(3, 22))))?;
canvas.expect_toggled(
    by_role(Role::GridCell).named(calendar.month_name(day(3, 22))),
    true,
)?;
canvas.click(by_role(Role::Button).named(calendar.year_name(day(3, 22))))?;
canvas.click(by_role(Role::GridCell).named(calendar.year_name(july)))?;
canvas.click(by_role(Role::GridCell).named(calendar.month_name(july)))?;
canvas.expect(grid(july))?;
canvas.expect_focused(cell(july))?;

[preview "A range" signals(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:themes]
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

[preview "Several months" signals(stay:Some(DateRange::new(day(3, 25), day(4, 3)))) tags:[stateful] matrix:themes]
date_picker label:"Stay" range:stay months:3

[play]
canvas.expect(by_role(Role::Grid).named("March 2024"))?;
canvas.expect(by_role(Role::Grid).named("May 2024"))?;
canvas.expect(by_role(Role::Button).named("March 2024 \u{2013} May 2024"))?;

[preview "Presets" args(span:signal(None::<DateRange>)) tags:[stateful] matrix:themes]
date_picker label:"Report" range:span presets:(presets())

[play]
let week = by_role(Role::Button).named("Last 7 days");
let today = by_role(Role::Button).named("Today");
canvas.expect(by_role(Role::NamedGroup).named("Presets"))?;
canvas.click(week.clone())?;
canvas.expect_toggled(week.clone(), true)?;
canvas.click(today.clone())?;
canvas.expect_toggled(today.clone(), true)?;
canvas.expect_toggled(week.clone(), false)?;

[preview "From a button" signals(picked:Some(day(3, 15))) args(open:signal(false)) tags:[stateful] matrix:themes]
popover control:open label:"Delivery date" align:(AnchorAlign::Center)
    button slot:"trigger" variant:outline
            label:(picked.get().map_or_else(|| "Pick a date".to_string(), |date| format_date(date, Length::Long)))
        glyph slot:"leading" shape:Mark::Calendar
    date_picker label:"Delivery date" value:picked on_change:(move |_| open.set(false))

[play]
let opener = by_role(Role::Button).named("March 15, 2024");
canvas.click(opener.clone())?;
canvas.expect_focused(by_role(Role::GridCell).named("Friday, March 15, 2024"))?;
canvas.click(by_role(Role::GridCell).named("Friday, March 22, 2024"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect(by_role(Role::Button).named("March 22, 2024"))?;

[preview "Limits and booked days" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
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

[preview "Week numbers" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Delivery date" value:picked week_numbers

[preview "Persian calendar" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Delivery date" value:picked calendar:CalendarAlgorithm::Persian

[preview "Locales" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:(locale:[en es de ja fa ar-EG])]
date_picker label:"Delivery date" value:picked

[preview "Disabled" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_picker label:"Delivery date" value:picked disabled:true

[play]
canvas.expect_disabled(
    by_role(Role::GridCell).named("Friday, March 15, 2024"),
    true,
)?;

[preview "In a field" args(picked:signal(None::<Date<Iso>>)) tags:[stateful] matrix:themes snapshot:both]
field required description:"The day the parcel leaves the warehouse" error:(if picked.get().is_some() { None } else { Some(String::from("Pick a day it can leave")) })
    date_picker label:"Ships on" value:picked

[play]
let group = by_role(Role::NamedGroup).named("Ships on");
canvas.expect_no_text(crate::shared::REQUIRED_MARK)?;
canvas.expect_invalid(group.clone(), true)?;
canvas.expect_described(
    group.clone(),
    "Required. The day the parcel leaves the warehouse Pick a day it can leave",
)?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_invalid(group.clone(), false)?;
canvas.expect_described(group, "Required. The day the parcel leaves the warehouse")?;
