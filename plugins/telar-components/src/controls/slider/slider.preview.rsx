[logic]
use crate::{Format, LabelPlacement, SliderMark};
use std::rc::Rc;
use telar::preview::by_role;
use telar::{Axis, Key, NamedKey, Role};

const OPACITY_NOTE: &str = "How much of the layer shows through";

fn percent() -> Format {
    Rc::new(|share| format!("{:.0}%", share * 100.0))
}

fn frames() -> Format {
    Rc::new(|frame| format!("{frame:.0}"))
}

fn exposure() -> Format {
    Rc::new(|stops| format!("{stops:+.1}"))
}

fn exposure_marks() -> Vec<SliderMark> {
    vec![
        SliderMark::at(-2.0).labeled("−2"),
        SliderMark::at(0.0).labeled("0"),
        SliderMark::at(2.0).labeled("+2"),
    ]
}

fn zoom_marks() -> Vec<SliderMark> {
    vec![
        SliderMark::at(25.0).labeled("25%"),
        SliderMark::at(100.0).labeled("100%"),
        SliderMark::at(200.0).labeled("200%"),
        SliderMark::at(400.0).labeled("400%"),
    ]
}

[previews "Controls/Slider" layout:centered props:(SliderProps<f32>)]
One thumb or several dragged along a track over a range, or stepped with the arrow keys. Each thumb is a slider to a reader, called by the label and heard at its value, in the words `format` writes it in when there is one.

[preview "Default" args(value:0.4f32) controls(value:range(0, 1).step(0.01).slider) matrix:[(mode size) (mode tone)]]
slider label:"Opacity" value:value readout:true format:(percent()) size:regular tone:accent orientation:horizontal label_placement:LabelPlacement::Above label_hidden:false disabled:false on_change:(|_| {})

[play]
let opacity = by_role(Role::Slider).named("Opacity");
canvas.expect_value(opacity.clone(), "40%")?;
canvas.tab()?;
canvas.expect_focused(opacity.clone())?;
canvas.press(Key::Named(NamedKey::ArrowRight))?;
canvas.expect_value(opacity.clone(), 0.45)?;
canvas.expect_text("45%")?;
canvas.expect_action("on_change", 1)?;
canvas.drag(opacity.clone(), 400.0, 0.0)?;
canvas.expect_value(opacity.clone(), "100%")?;
canvas.expect_text("100%")?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(opacity.clone(), 0.0)?;
canvas.press(Key::Named(NamedKey::PageDown))?;
canvas.expect_value(opacity.clone(), "0%")?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(opacity.clone(), 1.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.expect_value(opacity.clone(), "10%")?;
canvas.click_outside(opacity)?;

[preview "Disabled" matrix:themes]
slider label:"Opacity" value:(signal(0.4f32)) readout format:(percent()) disabled:true

[play]
let opacity = by_role(Role::Slider).named("Opacity");
canvas.expect_disabled(opacity.clone(), true)?;
canvas.expect_value(opacity.clone(), "40%")?;
canvas.expect_accessible()?;

[preview "Stepped, with ticks" tags:[stateful]]
slider label:"Corner radius" value:(signal(8.0f32)) range:(0.0..=32.0) step:4 marks:(SliderMark::steps(0.0..=32.0, 4.0))

[play]
let radius = by_role(Role::Slider).named("Corner radius");
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowRight))?;
canvas.expect_value(radius.clone(), 12.0)?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_value(radius.clone(), 4.0)?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.expect_value(radius.clone(), 8.0)?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.click_outside(radius)?;

[preview "Range" tags:[stateful] matrix:themes props:(SliderProps<[f32; 2]>)]
slider label:"Frames" value:(signal([12.0f32, 48.0])) range:(0.0..=120.0) step:1 readout format:(frames())

[play]
let first = by_role(Role::Slider).named("Frames, 1 of 2");
let last = by_role(Role::Slider).named("Frames, 2 of 2");
canvas.expect_text("12 – 48")?;
canvas.tab()?;
canvas.expect_focused(first.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(first.clone(), 48.0)?;
canvas.tab()?;
canvas.expect_focused(last.clone())?;
canvas.press(Key::Named(NamedKey::ArrowRight))?;
canvas.expect_value(last.clone(), 49.0)?;
canvas.expect_value(first.clone(), 48.0)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(last.clone(), 120.0)?;
canvas.click_outside(last)?;

[preview "Several thumbs" props:(SliderProps<[f32; 3]>)]
slider label:"Gradient stops" value:(signal([0.0f32, 0.35, 1.0])) readout format:(percent())

[play]
canvas.expect_value(by_role(Role::Slider).named("Gradient stops, 2 of 3"), "35%")?;
canvas.expect_text("0% – 35% – 100%")?;

[preview "Labeled marks" matrix:themes]
slider label:"Zoom" value:(signal(100.0f32)) range:(25.0..=400.0) marks:(zoom_marks())

[play]
canvas.expect_text("200%")?;
canvas.expect_value(by_role(Role::Slider).named("Zoom"), 100.0)?;

[preview "Right to left" dir:rtl tags:[stateful]]
slider label:"Opacity" value:(signal(0.4f32)) readout format:(percent())

[play]
let opacity = by_role(Role::Slider).named("Opacity");
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_value(opacity.clone(), "45%")?;
canvas.drag(opacity.clone(), -400.0, 0.0)?;
canvas.expect_value(opacity.clone(), "100%")?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.press(Key::Named(NamedKey::PageUp))?;
canvas.expect_value(opacity.clone(), "40%")?;
canvas.click_outside(opacity)?;

[preview "Vertical" matrix:(mode dir) tags:[stateful]]
slider label:"Exposure" orientation:(Axis::Vertical) value:(signal(0.5f32)) range:(-2.0..=2.0) step:0.5 readout format:(exposure()) marks:(exposure_marks())

[play]
let exposure = by_role(Role::Slider).named("Exposure");
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(exposure.clone(), "+1.0")?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(exposure.clone(), 0.0)?;
canvas.click_outside(exposure)?;

[preview "In a field" matrix:themes]
field description:OPACITY_NOTE
    slider label:"Opacity" value:(signal(0.4f32)) readout format:(percent())

[play]
canvas.expect_described(by_role(Role::Slider).named("Opacity"), OPACITY_NOTE)?;
