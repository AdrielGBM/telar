[logic]
use telar::Role;
use telar::preview::by_role;
use telar_i18n::{Date, Iso};

use crate::DateRange;

fn day(month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(2024, month, day).unwrap()
}

[previews "Controls/Date range input" layout:centered]
A range of days typed as two dates a part at a time, the first moving on into the last once typed full, or picked from a calendar its button opens, which closes once the range's last day is picked.

[preview "Default" args(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) values(size:ControlSize::Regular) tags:[stateful] matrix:(mode size)]
date_range_input label:"Stay" value:stay size:size on_change:(|_| {})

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
canvas.expect_action("on_change", 2)?;

[preview "Several months in the picker" args(stay:Some(DateRange::new(day(3, 25), day(4, 3)))) tags:[stateful] matrix:themes]
date_range_input label:"Stay" value:stay months:2

[preview "The last day before the first" values(stay:signal(None::<DateRange>)) tags:[stateful] matrix:themes]
date_range_input label:"Stay" value:stay

[play]
let year = |at| by_role(Role::SpinButton).named("Year").nth(at);
canvas.type_text(
    by_role(Role::SpinButton).named("Month").nth(0),
    "0315202403102024",
)?;
canvas.expect_inside(year(1), by_role(Role::NamedGroup).named("End date"))?;
canvas.expect_invalid(year(0), false)?;
canvas.expect_invalid(year(1), true)?;

[preview "Locales" args(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:(locale:[en es de ja fa ar-EG])]
date_range_input label:"Stay" value:stay

[preview "Disabled" args(stay:Some(DateRange::new(day(3, 11), day(3, 15)))) tags:[stateful] matrix:themes]
date_range_input label:"Stay" value:stay disabled:true
