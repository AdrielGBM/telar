[logic]
use std::rc::Rc;

use telar::preview::by_role;
use telar::{Key, NamedKey, Role};
use telar_i18n::{Date, Iso};

use crate::{DatePreset, DateRange, today};
use telar_i18n::{Calendar, DateStep};

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).unwrap()
}

fn weekend(date: Date<Iso>) -> bool {
    matches!(date.weekday() as u8, 6 | 7)
}

fn presets() -> Vec<DatePreset> {
    let today = today().unwrap_or(day(3, 15));
    let back = |days: i32| {
        Calendar::current(None)
            .step(today, DateStep::Days(-days))
            .unwrap_or(today)
    };
    vec![
        DatePreset::range("Last 7 days", DateRange::new(back(6), today)),
        DatePreset::range("Last 30 days", DateRange::new(back(29), today)),
    ]
}

[previews "Controls/Date input" layout:centered]
A date typed a part at a time, in the order and with the marks the active locale writes one in numbers, or picked from a calendar its button opens; with a range, its first and its last date, the first moving on into the last once typed full, and a picker that closes once the last day is picked. Each part moves on to the next once typed full, steps with Up and Down, and Left and Right walk between them.

[preview "Default" args(picked:Some(day(3, 15))) tags:[stateful] matrix:[(mode size) (mode dir)]]
date_input label:"Date input" value:picked size:regular tone:accent on_change:(|_| {})

[play]
let month = by_role(Role::SpinButton).named("Month");
let days = by_role(Role::SpinButton).named("Day");
let year = by_role(Role::SpinButton).named("Year");
canvas.expect_value(month.clone(), "March")?;
canvas.expect_value(days.clone(), 15.0)?;
canvas.click(by_role(Role::Label).named("Date input"))?;
canvas.expect_focused(month.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(month.clone(), "April")?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(month.clone(), "March")?;
canvas.expect_focused(month.clone())?;
canvas.type_text(month.clone(), "7")?;
canvas.expect_focused(days.clone())?;
canvas.type_text(days.clone(), "4")?;
canvas.expect_focused(year.clone())?;
canvas.expect_value(month.clone(), "July")?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(year.clone(), 2025.0)?;
canvas.expect_action("on_change", 5)?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_focused(days.clone())?;
canvas.click(by_role(Role::Button).named("Choose date"))?;
canvas.expect(by_role(Role::Grid).named("July 2025"))?;
canvas.click(by_role(Role::GridCell).named("Monday, July 21, 2025"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_value(days.clone(), 21.0)?;

[preview "Empty" values(picked:signal(None::<Date<Iso>>)) tags:[stateful] matrix:themes]
date_input label:"Birth date" value:picked

[play]
let month = by_role(Role::SpinButton).named("Month");
canvas.type_text(month.clone(), "12")?;
canvas.expect_value(month.clone(), "December")?;
canvas.expect_focused(by_role(Role::SpinButton).named("Day"))?;

[preview "A date it does not have" values(picked:signal(None::<Date<Iso>>)) tags:[stateful] matrix:themes]
date_input label:"Appointment" value:picked min:(day(3, 4)) max:(day(4, 26)) unavailable:(Rc::new(weekend) as Rc<dyn Fn(Date<Iso>) -> bool>)

[play]
let field = by_role(Role::SpinButton).named("Month");
canvas.tab()?;
canvas.type_text(field.clone(), "2302024")?;
canvas.expect_value(by_role(Role::SpinButton).named("Day"), 30.0)?;
canvas.expect_value(by_role(Role::SpinButton).named("Year"), 2024.0)?;
canvas.expect_invalid(field.clone(), true)?;

[preview "A range" args(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:themes]
date_input label:"Stay" range:stay on_range_change:(|_| {})

[play]
let start = by_role(Role::NamedGroup).named("Start date");
let end = by_role(Role::NamedGroup).named("End date");
canvas.expect(start.clone())?;
canvas.expect(end.clone())?;
canvas.click(by_role(Role::Button).named("Choose date"))?;
canvas.expect_focused(by_role(Role::GridCell).named("Monday, March 11, 2024"))?;
canvas.click(by_role(Role::GridCell).named("Monday, March 18, 2024"))?;
canvas.expect(by_role(Role::Dialog))?;
canvas.click(by_role(Role::GridCell).named("Friday, March 22, 2024"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_action("on_range_change", 2)?;

[preview "A range with presets" values(span:signal(None::<DateRange>)) tags:[stateful] matrix:themes]
date_input label:"Report" range:span presets:(presets()) on_range_change:(|_| {})

[play]
canvas.click(by_role(Role::Button).named("Choose date"))?;
canvas.click(by_role(Role::Button).named("Last 7 days"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_action("on_range_change", 1)?;

[preview "A range across months" args(stay:Some(DateRange::new(day(3, 25), day(4, 3)))) tags:[stateful] matrix:themes]
date_input label:"Stay" range:stay months:2

[preview "A range ending before it starts" values(stay:signal(None::<DateRange>)) tags:[stateful] matrix:themes]
date_input label:"Stay" range:stay

[play]
let year = |at| by_role(Role::SpinButton).named("Year").nth(at);
canvas.type_text(
    by_role(Role::SpinButton).named("Month").nth(0),
    "0315202403102024",
)?;
canvas.expect_inside(year(1), by_role(Role::NamedGroup).named("End date"))?;
canvas.expect_invalid(year(0), false)?;
canvas.expect_invalid(year(1), true)?;

[preview "Locales" args(picked:Some(day(3, 15)), stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:(locale:[en es de ja fa ar-EG])]
col gap:16
    date_input label:"Delivery date" value:picked
    date_input label:"Stay" range:stay

[preview "Disabled" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_input label:"Delivery date" value:picked disabled:true

[preview "Leading and trailing" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_input label:"Delivery date" value:picked
    glyph slot:"leading" shape:Mark::Calendar
    button slot:"trailing" label:"Clear" variant:ghost size:small on_press:(move || picked.set(None))

[play]
let days = by_role(Role::SpinButton).named("Day");
canvas.expect_value(days.clone(), 15.0)?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect(by_role(Role::Button).named("Choose date"))?;

[preview "In a form" values(booked:signal(false)) tags:[stateful] matrix:themes]
form label:"Book a flight" on_submit:(move || booked.set(true))
    field required description:"The day you fly out"
        date_input label:"Departure date"
    button label:"Book" submit
    if booked.get()
        text "Booked"

[play]
let month = by_role(Role::SpinButton).named("Month");
canvas.expect_required(month.clone(), true)?;
canvas.expect_required(by_role(Role::SpinButton).named("Year"), true)?;
canvas.click(by_role(Role::Button).named("Book"))?;
canvas.expect_no_text("Booked")?;
canvas.expect_invalid(month.clone(), true)?;
canvas.expect_described(month.clone(), "The day you fly out Choose a date.")?;
canvas.type_text(month.clone(), "12")?;
canvas.expect_invalid(month.clone(), true)?;
canvas.expect_described(month.clone(), "The day you fly out Enter the whole date.")?;
canvas.type_text(by_role(Role::SpinButton).named("Day"), "15")?;
canvas.type_text(by_role(Role::SpinButton).named("Year"), "2024")?;
canvas.expect_invalid(month, false)?;
canvas.click(by_role(Role::Button).named("Book"))?;
canvas.expect_text("Booked")?;
