[logic]
use std::rc::Rc;

use telar::preview::by_role;
use telar::{Direction, Key, NamedKey, Role};
use telar_i18n::{Calendar, Date, DateField, DatePiece, DateStep, Iso};

use crate::{DatePreset, DateRange, strings, today};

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

[preview "Default" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
date_input label:"Date input" value:picked size:regular tone:accent on_change:(|_| {})

[play]
let calendar = canvas.within(|| Calendar::current(None));
let [month, days, year] = [strings::MONTH, strings::DAY, strings::YEAR]
    .map(|key| by_role(Role::SpinButton).named(canvas.within(|| strings::text(key))));
let part = |field: DateField| match field {
    DateField::Day => days.clone(),
    DateField::Month => month.clone(),
    DateField::Year => year.clone(),
};
let choose = by_role(Role::Button).named(canvas.within(|| strings::text(strings::CHOOSE_DATE)));
let typed: Vec<DateField> = calendar
    .numeric_layout()
    .iter()
    .filter_map(|piece| match piece {
        DatePiece::Field(DateField::Year) | DatePiece::Between(_) => None,
        DatePiece::Field(field) => Some(*field),
    })
    .collect();
let back = match calendar.numeric_reads() {
    Direction::Ltr => NamedKey::ArrowLeft,
    Direction::Rtl => NamedKey::ArrowRight,
};
let july = Date::try_new_iso(2025, 7, 21).unwrap();
canvas.expect_value(month.clone(), calendar.month_name(day(3, 15)).as_str())?;
canvas.expect_value(days.clone(), 15.0)?;
canvas.click(by_role(Role::Label).named("Date input"))?;
canvas.expect_focused(part(typed[0]))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
match typed[0] {
    DateField::Month => {
        canvas.expect_value(month.clone(), calendar.month_name(day(4, 15)).as_str())?
    }
    DateField::Day => canvas.expect_value(days.clone(), 16.0)?,
    DateField::Year => canvas.expect_value(year.clone(), 2025.0)?,
}
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(month.clone(), calendar.month_name(day(3, 15)).as_str())?;
canvas.expect_value(days.clone(), 15.0)?;
for field in &typed {
    canvas.expect_focused(part(*field))?;
    let text = match field {
        DateField::Month => "7",
        DateField::Day | DateField::Year => "4",
    };
    canvas.type_text(part(*field), text)?;
}
canvas.expect_focused(year.clone())?;
canvas.expect_value(month.clone(), calendar.month_name(july).as_str())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(year.clone(), 2025.0)?;
canvas.expect_action("on_change", 5)?;
canvas.press(Key::Named(back))?;
canvas.expect_focused(part(typed[typed.len() - 1]))?;
canvas.click(choose)?;
canvas.expect(by_role(Role::Grid).named(calendar.month_title(july)))?;
canvas.click(by_role(Role::GridCell).named(calendar.full_date(july)))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_value(days.clone(), 21.0)?;

[preview "Empty" args(picked:signal(None::<Date<Iso>>)) tags:[stateful] matrix:themes]
date_input label:"Birth date" value:picked

[play]
let month = by_role(Role::SpinButton).named("Month");
canvas.type_text(month.clone(), "12")?;
canvas.expect_value(month.clone(), "December")?;
canvas.expect_focused(by_role(Role::SpinButton).named("Day"))?;

[preview "A date it does not have" args(picked:signal(None::<Date<Iso>>)) tags:[stateful] matrix:themes]
date_input label:"Appointment" value:picked min:(day(3, 4)) max:(day(4, 26)) unavailable:weekend

[play]
let field = by_role(Role::SpinButton).named("Month");
canvas.tab()?;
canvas.type_text(field.clone(), "2302024")?;
canvas.expect_value(by_role(Role::SpinButton).named("Day"), 30.0)?;
canvas.expect_value(by_role(Role::SpinButton).named("Year"), 2024.0)?;
canvas.expect_invalid(field.clone(), true)?;

[preview "A range" signals(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:themes]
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

[preview "A range with presets" args(span:signal(None::<DateRange>)) tags:[stateful] matrix:themes]
date_input label:"Report" range:span presets:(presets()) on_range_change:(|_| {})

[play]
canvas.click(by_role(Role::Button).named("Choose date"))?;
canvas.click(by_role(Role::Button).named("Last 7 days"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_action("on_range_change", 1)?;

[preview "A range across months" signals(stay:Some(DateRange::new(day(3, 25), day(4, 3)))) tags:[stateful] matrix:themes]
date_input label:"Stay" range:stay months:2

[preview "A range ending before it starts" args(stay:signal(None::<DateRange>)) tags:[stateful] matrix:themes]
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

[preview "Locales" signals(picked:Some(day(3, 15)), stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:(locale:[en es de ja fa ar-EG])]
col gap:16
    date_input label:"Delivery date" value:picked
    date_input label:"Stay" range:stay

[preview "Disabled" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_input label:"Delivery date" value:picked disabled:true

[preview "Leading and trailing" signals(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_input label:"Delivery date" value:picked
    mark slot:"leading" name:Mark::Calendar
    button slot:"trailing" label:"Clear" variant:ghost size:small on_press:(move |_| picked.set(None))

[play]
let days = by_role(Role::SpinButton).named("Day");
canvas.expect_value(days.clone(), 15.0)?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect(by_role(Role::Button).named("Choose date"))?;

[preview "In a form" args(booked:signal(false)) tags:[stateful] matrix:themes]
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

[preview "A date refused in a form" args(stay:signal(None::<DateRange>), booked:signal(false)) tags:[stateful] matrix:themes]
form label:"Book a room" on_submit:(move || booked.set(true))
    field
        date_input label:"Visit" min:(day(3, 4)) max:(day(4, 26)) unavailable:weekend
    field
        date_input label:"Stay" range:stay
    button label:"Book" submit
    if booked.get()
        text "Booked"

[play]
let month = |at| by_role(Role::SpinButton).named("Month").nth(at);
let book = by_role(Role::Button).named("Book");
let mut refused = |at: usize, typed: &str, reason: &str| {
    canvas.type_text(month(at), typed)?;
    canvas.click(book.clone())?;
    canvas.expect_no_text("Booked")?;
    canvas.expect_focused(month(at))?;
    canvas.expect_invalid(month(at), true)?;
    canvas.expect_described(month(at), reason)
};
refused(
    1,
    "0315202403102024",
    "The end date comes before the start date.",
)?;
refused(0, "02302024", "That date does not exist.")?;
refused(0, "03162024", "That day is not available.")?;
refused(
    0,
    "05012024",
    "Enter a date from March 4, 2024 to April 26, 2024.",
)?;
canvas.expect_accessible()?;
