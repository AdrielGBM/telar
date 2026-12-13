[logic]
use std::rc::Rc;

use telar::preview::by_role;
use telar::{Key, NamedKey, Role};
use telar_i18n::{Date, Iso};

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).unwrap()
}

fn weekend(date: Date<Iso>) -> bool {
    matches!(date.weekday() as u8, 6 | 7)
}

[previews "Controls/Date input" layout:centered]
A date typed a part at a time, in the order and with the marks the active locale writes one in numbers, or picked from a calendar its button opens. Each part moves on to the next once typed full, steps with Up and Down, and Left and Right walk between them.

[preview "Default" args(picked:Some(day(3, 15))) values(size:ControlSize::Regular) tags:[stateful] matrix:(mode size)]
date_input label:"Delivery date" value:picked size:size on_change:(|_| {})

[play]
let month = by_role(Role::SpinButton).named("Month");
let days = by_role(Role::SpinButton).named("Day");
let year = by_role(Role::SpinButton).named("Year");
canvas.expect_value(month.clone(), "March")?;
canvas.expect_value(days.clone(), 15.0)?;
canvas.tab()?;
canvas.expect_focused(month.clone())?;
canvas.type_text(month.clone(), "7")?;
canvas.expect_focused(days.clone())?;
canvas.type_text(days.clone(), "4")?;
canvas.expect_focused(year.clone())?;
canvas.expect_value(month.clone(), "July")?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(year.clone(), 2025.0)?;
canvas.expect_action("on_change", 3)?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_focused(days.clone())?;
canvas.click(by_role(Role::Button).named("Choose date"))?;
canvas.expect(by_role(Role::Grid).named("July 2025"))?;
canvas.click(by_role(Role::GridCell).named("Monday, July 21, 2025"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_value(days.clone(), 21.0)?;

[preview "Right to left" args(picked:Some(day(3, 15))) tags:[stateful] matrix:(mode dir)]
date_input label:"Delivery date" value:picked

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

[preview "Locales" args(picked:Some(day(3, 15))) tags:[stateful] matrix:(locale:[en es de ja fa ar-EG])]
date_input label:"Delivery date" value:picked

[preview "Disabled" args(picked:Some(day(3, 15))) tags:[stateful] matrix:themes]
date_input label:"Delivery date" value:picked disabled:true
