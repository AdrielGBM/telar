[logic]
use crate::LabelPlacement;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FORMAT_ERROR: &str = "Choose a format to export";

[previews "Controls/Select" layout:centered props:(SelectProps<&'static str>)]
A field that opens a list of choices and keeps the one picked. A reader hears its label as its name and the choice it holds as its value; the keyboard opens the list and walks it while focus stays on the field.

[preview "Default" args(value:Some("png")) matrix:(mode size)]
select label:"Format" value:value size:regular label_placement:LabelPlacement::Above disabled:false on_select:(|_| {})
    option value:"png" label:"PNG"
    option value:"jpg" label:"JPG"
    option value:"svg" label:"SVG"
    option value:"pdf" label:"PDF"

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

[preview "Disabled" matrix:themes]
select label:"Format" value:(signal(Some("pdf"))) disabled:true
    option value:"png" label:"PNG"
    option value:"jpg" label:"JPG"
    option value:"svg" label:"SVG"
    option value:"pdf" label:"PDF"

[play]
let format = by_role(Role::ComboBox).named("Format");
canvas.expect_disabled(format.clone(), true)?;
canvas.expect_expanded(format, false)?;
canvas.expect_accessible()?;

[preview "Nothing chosen" matrix:themes]
select label:"Export as" value:(signal(None::<&'static str>))
    option value:"png" label:"PNG"
    option value:"jpg" label:"JPG"
    option value:"svg" label:"SVG"
    option value:"pdf" label:"PDF"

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
select label:"Blend mode" value:(signal(Some("normal")))
    option value:"normal" label:"Normal" hint:"Default"
    separator
    group label:"Darken"
        option value:"darken" label:"Darken"
        option value:"multiply" label:"Multiply"
        option value:"burn" label:"Color burn" disabled
    separator
    group label:"Lighten"
        option value:"lighten" label:"Lighten"
        option value:"screen" label:"Screen"

[play]
let blend = by_role(Role::ComboBox).named("Blend mode");
canvas.click(blend.clone())?;
canvas.expect_text("Darken")?;
canvas.expect_described(by_role(Role::Option).named("Normal"), "Default")?;
canvas.expect_described(by_role(Role::Option).named("Multiply"), "Darken")?;
canvas.expect_disabled(by_role(Role::Option).named("Color burn"), true)?;
canvas.expect_expanded(blend, true)?;

[preview "Long list" tags:[stateful] props:(SelectProps<u32>)]
select label:"Restore" value:(signal(Some(1u32)))
    for n in 1..=40u32
        option value:n label:(format!("Version {n}"))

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
    select label:"Format" value:format
        option value:"png" label:"PNG"
        option value:"jpg" label:"JPG"
        option value:"svg" label:"SVG"
        option value:"pdf" label:"PDF"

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

[preview "With search" values(font:signal(Some("inter"))) tags:[stateful] matrix:themes]
select label:"Font" value:font search on_select:(|_| {})
    group label:"Sans serif"
        option value:"inter" label:"Inter"
        option value:"roboto" label:"Roboto"
        option value:"open-sans" label:"Open Sans"
        option value:"lato" label:"Lato"
        option value:"montserrat" label:"Montserrat"
        option value:"source-sans" label:"Source Sans"
        option value:"noto-sans" label:"Noto Sans"
    separator
    group label:"Serif"
        option value:"merriweather" label:"Merriweather"
        option value:"playfair" label:"Playfair Display"
        option value:"lora" label:"Lora"
        option value:"source-serif" label:"Source Serif"
    separator
    group label:"Monospace"
        option value:"jetbrains-mono" label:"JetBrains Mono"
        option value:"fira-code" label:"Fira Code"
        option value:"source-code" label:"Source Code Pro"
        option value:"plex-mono" label:"IBM Plex Mono"

[play]
let font = by_role(Role::ComboBox).named("Font");
let field = by_role(Role::TextInput);
canvas.click(font.clone())?;
canvas.expect_expanded(font.clone(), true)?;
canvas.expect_focused(field.clone())?;
canvas.expect_cursor(by_role(Role::Option).named("Inter"))?;
canvas.expect_accessible()?;
canvas.type_text(field.clone(), "mono")?;
canvas.expect_cursor(by_role(Role::Option).named("JetBrains Mono"))?;
canvas.expect_absent(by_role(Role::Option).named("Inter"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::Option).named("Fira Code"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(font.clone(), false)?;
canvas.expect_value(font.clone(), "Fira Code")?;
canvas.expect_action("on_select", 1)?;
canvas.expect_focused(font.clone())?;
canvas.click(font.clone())?;
canvas.expect_value(field.clone(), "")?;
canvas.expect_cursor(by_role(Role::Option).named("Fira Code"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(font.clone(), false)?;
canvas.expect_value(font.clone(), "Fira Code")?;
canvas.click(font.clone())?;
canvas.type_text(field.clone(), "lora")?;
canvas.press(Key::Named(NamedKey::Tab))?;
canvas.expect_expanded(font.clone(), false)?;
canvas.expect_value(font.clone(), "Lora")?;
canvas.expect_action("on_select", 2)?;
canvas.click(font.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(font.clone())?;
canvas.press(Key::Char('p'))?;
canvas.expect_expanded(font.clone(), true)?;
canvas.expect_value(field.clone(), "p")?;
canvas.type_text(field.clone(), "lex")?;
canvas.expect_cursor(by_role(Role::Option).named("IBM Plex Mono"))?;
canvas.expect_accessible()?;
