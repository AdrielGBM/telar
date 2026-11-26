[logic]
use crate::NumberButtons;
use crate::shared;
use telar::preview::by_role;
use telar::{ControlSize, Key, NamedKey, Role};

[previews "Controls/Number input" layout:centered]
A number typed in place, stepped from the keyboard, by its buttons or by dragging it. A reader hears one spin button, and finds its buttons by name without stopping at them on Tab.

[preview "Default" matrix:themes]
number_input label:"Quantity" range:(0.0..=99.0) value:(signal(1.0)) on_change:(|_| {})

[play]
let quantity = by_role(Role::SpinButton).named("Quantity");
canvas.expect_value(quantity.clone(), 1.0)?;
canvas.click(by_role(Role::Button).named("Increase"))?;
canvas.expect_value(quantity.clone(), 2.0)?;
canvas.click(by_role(Role::Button).named("Decrease"))?;
canvas.expect_value(quantity.clone(), 1.0)?;
canvas.click(quantity.clone())?;
canvas.expect_focused(quantity.clone())?;
canvas.press(Key::Char('1'))?;
canvas.press(Key::Char('2'))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(quantity.clone(), 12.0)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(quantity.clone(), 13.0)?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.expect_value(quantity.clone(), 23.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(quantity.clone(), 0.0)?;
canvas.click_outside(quantity.clone())?;
canvas.drag(quantity.clone(), 40.0, 0.0)?;
canvas.expect_value(quantity.clone(), 10.0)?;
canvas.drag(quantity.clone(), 0.0, -20.0)?;
canvas.expect_value(quantity.clone(), 15.0)?;
canvas.click(quantity.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(quantity.clone(), 99.0)?;

[preview "With a unit" matrix:themes]
number_input label:"Width" unit:"px" range:(1.0..=4096.0) buttons:(NumberButtons::End) value:(signal(1280.0))

[play]
let width = by_role(Role::SpinButton).named("Width");
canvas.expect_value(width.clone(), 1280.0)?;
canvas.type_text(width.clone(), "640 px")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(width.clone(), 640.0)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(width.clone(), 590.0)?;
canvas.press(Key::Char('x'))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(width, 590.0)?;

[preview "Where the buttons stand"]
col gap:(shared::gap_md(ControlSize::Regular))
    number_input label:"Sides" value:(signal(4.0))
    number_input label:"Start" buttons:(NumberButtons::Start) value:(signal(4.0))
    number_input label:"End" buttons:(NumberButtons::End) value:(signal(4.0))
    number_input label:"None" buttons:(NumberButtons::None) value:(signal(4.0))

[preview "In a field" matrix:themes]
field description:"In pixels, from 1 to 4096."
    number_input label:"Width" unit:"px" range:(1.0..=4096.0) buttons:(NumberButtons::End) value:(signal(1280.0))

[preview "Sizes"]
col gap:(shared::gap_md(ControlSize::Regular))
    number_input label:"Small" size:small value:(signal(12.0))
    number_input label:"Regular" size:regular value:(signal(12.0))
    number_input label:"Large" size:large value:(signal(12.0))
