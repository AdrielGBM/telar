[logic]
use crate::{LabelPlacement, NumberButtons, strings};
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const WIDTH_NOTE: &str = "In pixels, from 1 to 4096.";

[previews "Controls/Number input" layout:centered]
A number typed in place, stepped from the keyboard, by its buttons or by dragging it. A reader hears one spin button, and finds its buttons by name without stopping at them on Tab.

[preview "Default" signals(value:1.0f32) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
number_input label:"Number input" range:(0.0..=99.0) value:value unit:"" size:regular tone:accent buttons:NumberButtons::Sides label_placement:LabelPlacement::Above disabled:false on_change:(|_| {})

[play]
let input = by_role(Role::SpinButton).named("Number input");
canvas.click(by_role(Role::Label).named("Number input"))?;
canvas.expect_focused(input.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(input.clone(), 2.0)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(input.clone(), 1.0)?;
let [increase, decrease] =
    [strings::INCREASE, strings::DECREASE].map(|key| canvas.within(|| strings::text(key)));
canvas.click_outside(input.clone())?;
canvas.click(by_role(Role::Button).named(increase))?;
canvas.expect_value(input.clone(), 2.0)?;
canvas.expect_action("on_change", 3)?;
canvas.click(by_role(Role::Button).named(decrease))?;
canvas.expect_value(input.clone(), 1.0)?;
canvas.expect_action("on_change", 4)?;
canvas.click(input.clone())?;
canvas.expect_focused(input.clone())?;
canvas.press(Key::Char('1'))?;
canvas.press(Key::Char('2'))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(input.clone(), 12.0)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(input.clone(), 13.0)?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.expect_value(input.clone(), 23.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(input.clone(), 0.0)?;
canvas.click_outside(input.clone())?;
canvas.drag(input.clone(), 40.0, 0.0)?;
canvas.expect_value(input.clone(), 10.0)?;
canvas.drag(input.clone(), 0.0, -20.0)?;
canvas.expect_value(input.clone(), 15.0)?;
canvas.click(input.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(input.clone(), 99.0)?;

[preview "Disabled" matrix:themes]
number_input label:"Quantity" value:(signal(12.0)) disabled:true

[play]
let quantity = by_role(Role::SpinButton).named("Quantity");
canvas.expect_disabled(quantity.clone(), true)?;
canvas.expect_value(quantity, 12.0)?;
canvas.expect_accessible()?;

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

[preview "Where the buttons stand" viewport:280x72 matrix:(mode buttons)]
number_input label:"Sides" value:(signal(4.0)) buttons:NumberButtons::Sides

[preview "In a field" matrix:themes]
field description:WIDTH_NOTE
    number_input label:"Width" unit:"px" range:(1.0..=4096.0) buttons:(NumberButtons::End) value:(signal(1280.0))

[play]
canvas.expect_described(by_role(Role::SpinButton).named("Width"), WIDTH_NOTE)?;
