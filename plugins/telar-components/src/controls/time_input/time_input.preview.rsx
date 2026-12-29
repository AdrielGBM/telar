[logic]
use crate::strings;
use telar::preview::by_role;
use telar::{HourCycle, Key, NamedKey, Role};
use telar_i18n::{Clock, Time};

fn at(hour: u8, minute: u8) -> Time {
    Time::try_new(hour, minute, 0, 0).unwrap()
}

[previews "Controls/Time input" layout:centered]
A time of day typed a part at a time, in the order and with the marks the active locale writes one, on the clock it counts: twelve hours beside the half of the day, or the whole day. Each part moves on to the next once typed full, steps round its range with Up and Down, and Left and Right walk between them; the half of the day is set by the first letter of its name.

[preview "Default" signals(departure:Some(at(16, 5))) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
time_input label:"Time input" value:departure size:regular tone:accent on_change:(|_| {})

[play]
let [hour, minute, period] = [strings::HOUR, strings::MINUTE, strings::PERIOD]
    .map(|key| by_role(Role::SpinButton).named(canvas.within(|| strings::text(key))));
let [morning, afternoon] = [false, true]
    .map(|afternoon| canvas.within(|| Clock::current(None).period_name(afternoon).to_string()));
canvas.expect_value(hour.clone(), 4.0)?;
canvas.expect_value(period.clone(), afternoon.as_str())?;
canvas.click(by_role(Role::Label).named("Time input"))?;
canvas.expect_focused(hour.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(hour.clone(), 5.0)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(hour.clone(), 4.0)?;
canvas.expect_focused(hour.clone())?;
canvas.type_text(hour.clone(), "9")?;
canvas.expect_focused(minute.clone())?;
canvas.type_text(minute.clone(), "30")?;
canvas.expect_value(minute.clone(), 30.0)?;
canvas.expect_focused(period.clone())?;
canvas.type_text(period.clone(), "a")?;
canvas.expect_value(period.clone(), morning.as_str())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(period.clone(), afternoon.as_str())?;
canvas.expect_action("on_change", 7)?;

[preview "Leading and trailing" signals(alarm:Some(at(7, 0))) tags:[stateful] matrix:themes]
time_input label:"Alarm" value:alarm hour_cycle:(HourCycle::Clock24)
    mark slot:"leading" name:Mark::Clock
    button slot:"trailing" label:"Clear" variant:ghost size:small on_press:(move |_| alarm.set(None))

[play]
let hour = by_role(Role::SpinButton).named("Hour");
canvas.expect_value(hour.clone(), 7.0)?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.click(hour.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(hour.clone(), 0.0)?;

[preview "Empty" args(departure:signal(None::<Time>)) tags:[stateful] matrix:themes]
time_input label:"Alarm" value:departure

[play]
let hour = by_role(Role::SpinButton).named("Hour");
canvas.type_text(hour.clone(), "7")?;
canvas.expect_focused(by_role(Role::SpinButton).named("Minute"))?;

[preview "With seconds" signals(lap:Some(Time::try_new(0, 4, 37, 0).unwrap())) tags:[stateful] matrix:themes]
time_input label:"Lap" value:lap seconds hour_cycle:(HourCycle::Clock24)

[preview "Out of hours" args(slot:signal(None::<Time>)) tags:[stateful] matrix:themes]
time_input label:"Appointment" value:slot min:(at(9, 0)) max:(at(17, 30)) hour_cycle:(HourCycle::Clock24)

[play]
let hour = by_role(Role::SpinButton).named("Hour");
canvas.tab()?;
canvas.type_text(hour.clone(), "1845")?;
canvas.expect_value(by_role(Role::SpinButton).named("Minute"), 45.0)?;
canvas.expect_invalid(hour.clone(), true)?;

[preview "Locales" signals(departure:Some(at(16, 5))) tags:[stateful] matrix:(locale:[en es de ko zh-Hant ar-EG fr-CA])]
time_input label:"Departure" value:departure seconds

[preview "Disabled" signals(departure:Some(at(16, 5))) tags:[stateful] matrix:themes]
time_input label:"Departure" value:departure disabled:true

[preview "In a form" args(set:signal(false)) tags:[stateful] matrix:themes]
form label:"Alarm" on_submit:(move || set.set(true))
    field required description:"When the alarm rings"
        time_input label:"Wake up at"
    button label:"Set alarm" submit
    if set.get()
        text "Alarm set"

[play]
let hour = by_role(Role::SpinButton).named("Hour");
canvas.expect_required(hour.clone(), true)?;
canvas.click(by_role(Role::Button).named("Set alarm"))?;
canvas.expect_no_text("Alarm set")?;
canvas.expect_invalid(hour.clone(), true)?;
canvas.expect_described(hour.clone(), "When the alarm rings Fill in this field.")?;
canvas.type_text(hour.clone(), "7")?;
canvas.expect_invalid(hour.clone(), true)?;
canvas.expect_described(hour.clone(), "When the alarm rings Enter the whole time.")?;
canvas.type_text(by_role(Role::SpinButton).named("Minute"), "30")?;
canvas.type_text(by_role(Role::SpinButton).named("AM/PM"), "a")?;
canvas.expect_invalid(hour, false)?;
canvas.click(by_role(Role::Button).named("Set alarm"))?;
canvas.expect_text("Alarm set")?;

[preview "A time refused in a form" args(booked:signal(false)) tags:[stateful] matrix:themes]
form label:"Book a table" on_submit:(move || booked.set(true))
    field
        time_input label:"Arrival" min:(at(9, 0)) max:(at(17, 30)) hour_cycle:(HourCycle::Clock24)
    field
        time_input label:"Reminder" hour_cycle:(HourCycle::Clock24)
    button label:"Book" submit
    if booked.get()
        text "Booked"

[play]
let hour = |at| by_role(Role::SpinButton).named("Hour").nth(at);
let mut refused = |at: usize, typed: &str, reason: &str| {
    canvas.type_text(hour(at), typed)?;
    canvas.click(by_role(Role::Button).named("Book"))?;
    canvas.expect_no_text("Booked")?;
    canvas.expect_focused(hour(at))?;
    canvas.expect_invalid(hour(at), true)?;
    canvas.expect_described(hour(at), reason)
};
refused(1, "2575", "That time does not exist.")?;
refused(0, "1845", "Enter a time from 09:00 to 17:30.")?;
canvas.expect_accessible()?;
