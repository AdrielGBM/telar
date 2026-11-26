[logic]
use crate::SelectOption;
use crate::shared;
use telar::preview::by_role;
use telar::{ControlSize, Key, NamedKey, Role};

const FORMAT_ERROR: &str = "Choose a format to export";

fn formats() -> Vec<SelectOption<&'static str>> {
    vec![
        SelectOption::new("png", "PNG"),
        SelectOption::new("jpg", "JPG"),
        SelectOption::new("svg", "SVG"),
        SelectOption::new("pdf", "PDF"),
    ]
}

fn blend_modes() -> Vec<SelectOption<&'static str>> {
    vec![
        SelectOption::new("normal", "Normal"),
        SelectOption::new("darken", "Darken").group("Darken"),
        SelectOption::new("multiply", "Multiply"),
        SelectOption::new("burn", "Color burn").disabled(true),
        SelectOption::new("lighten", "Lighten").group("Lighten"),
        SelectOption::new("screen", "Screen"),
    ]
}

fn versions() -> Vec<SelectOption<u32>> {
    (1..=40)
        .map(|n| SelectOption::new(n, format!("Version {n}")))
        .collect()
}

[previews "Controls/Select" layout:centered props:(SelectProps<&'static str>)]
A field that opens a list of choices and keeps the one picked. A reader hears its label as its name and the choice it holds as its value; the keyboard opens the list and walks it while focus stays on the field.

[preview "Default" matrix:themes]
select label:"Format" options:(formats()) value:(signal(Some("png"))) on_select:(|_| {})

[play]
let format = by_role(Role::ComboBox).named("Format");
canvas.expect_value(format.clone(), "PNG")?;
canvas.expect_expanded(format.clone(), false)?;
canvas.click(format.clone())?;
canvas.expect_expanded(format.clone(), true)?;
canvas.expect_toggled(by_role(Role::Option).named("PNG"), true)?;
canvas.click(by_role(Role::Option).named("SVG"))?;
canvas.expect_expanded(format.clone(), false)?;
canvas.expect_value(format.clone(), "SVG")?;
canvas.expect_action("on_select", 1)?;
canvas.expect_focused(format.clone())?;
canvas.press(Key::Char('j'))?;
canvas.expect_expanded(format.clone(), true)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(format.clone(), "JPG")?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(format.clone(), "JPG")?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(format.clone(), "PNG")?;
canvas.click_outside(format)?;

[preview "Nothing chosen" matrix:themes]
select label:"Export as" options:(formats())

[play]
let export = by_role(Role::ComboBox).named("Export as");
canvas.expect_text("Select")?;
canvas.tab()?;
canvas.expect_focused(export.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(export.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(export.clone(), false)?;
canvas.expect_text("Select")?;
canvas.click_outside(export)?;

[preview "Groups and hints" matrix:themes]
select label:"Blend mode" options:(blend_modes()) value:(signal(Some("normal")))

[play]
let blend = by_role(Role::ComboBox).named("Blend mode");
canvas.click(blend.clone())?;
canvas.expect_text("Darken")?;
canvas.expect(by_role(Role::Separator))?;
canvas.expect_disabled(by_role(Role::Option).named("Color burn"), true)?;
canvas.expect_expanded(blend, true)?;

[preview "Long list" tags:[stateful] props:(SelectProps<u32>)]
select label:"Restore" options:(versions()) value:(signal(Some(1)))

[play]
let restore = by_role(Role::ComboBox).named("Restore");
canvas.click(restore.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.click(by_role(Role::Option).named("Version 40"))?;
canvas.expect_value(restore.clone(), "Version 40")?;
canvas.click(restore)?;
canvas.expect_toggled(by_role(Role::Option).named("Version 40"), true)?;

[preview "In a field" values(format:signal(None::<&'static str>)) tags:[stateful] matrix:themes]
field required error:(if format.get().is_some() { None } else { Some(String::from(FORMAT_ERROR)) })
    select label:"Format" options:(formats()) value:format

[play]
let chosen = by_role(Role::ComboBox).named("Format");
canvas.expect_required(chosen.clone(), true)?;
canvas.expect_invalid(chosen.clone(), true)?;
canvas.expect_described(chosen.clone(), FORMAT_ERROR)?;
canvas.click(chosen.clone())?;
canvas.expect(by_role(Role::Option).named("PDF"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_invalid(chosen.clone(), true)?;
canvas.expect_text(FORMAT_ERROR)?;
canvas.click_outside(chosen)?;

[preview "Disabled" matrix:themes]
select label:"Format" options:(formats()) value:(signal(Some("pdf"))) disabled:true

[play]
let format = by_role(Role::ComboBox).named("Format");
canvas.expect_disabled(format.clone(), true)?;
canvas.expect_expanded(format, false)?;

[preview "Sizes"]
col gap:(shared::gap_md(ControlSize::Regular))
    select label:"Small" size:small options:(formats()) value:(signal(Some("png")))
    select label:"Regular" size:regular options:(formats()) value:(signal(Some("png")))
    select label:"Large" size:large options:(formats()) value:(signal(Some("png")))
