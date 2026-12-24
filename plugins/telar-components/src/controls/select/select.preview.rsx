[logic]
use crate::{LabelPlacement, Mark};
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FORMAT_ERROR: &str = "Choose a format to export";

[previews "Controls/Select" layout:centered props:(SelectProps<&'static str>)]
A field that opens a list of choices and keeps the one picked. Its choices are `option`s, each named by the `value:` it stands for, in `group`s under a heading where they belong together and with `separator`s between them; an `if` around one leaves it out. A reader hears its label as its name and the choice it holds as its value; the keyboard opens the list and walks it while focus stays on the field.

[preview "Default" args(value:Some("png")) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
select label:"Select" value:value size:regular label_placement:LabelPlacement::Above disabled:false loading:false on_change:(|_| {})
    option value:"png" label:"PNG"
    option value:"jpg" label:"JPG"
    option value:"svg" label:"SVG"
    option value:"pdf" label:"PDF"

[play]
let select = by_role(Role::ComboBox).named("Select");
canvas.click(by_role(Role::Label).named("Select"))?;
canvas.expect_focused(select.clone())?;
canvas.expect_expanded(select.clone(), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(select.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(select.clone(), "PNG")?;
canvas.expect_expanded(select.clone(), false)?;
canvas.click(select.clone())?;
canvas.expect_expanded(select.clone(), true)?;
canvas.expect_toggled(by_role(Role::Option).named("PNG"), true)?;
canvas.click(by_role(Role::Option).named("SVG"))?;
canvas.expect_expanded(select.clone(), false)?;
canvas.expect_value(select.clone(), "SVG")?;
canvas.expect_action("on_change", 1)?;
canvas.expect_focused(select.clone())?;
canvas.press(Key::Char('j'))?;
canvas.expect_expanded(select.clone(), true)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(select.clone(), "JPG")?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(select.clone(), "JPG")?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(select.clone(), "PNG")?;
canvas.click_outside(select)?;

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

[preview "Leading and trailing" values(format:signal(Some("svg"))) tags:[stateful] matrix:themes]
select label:"Export format" value:format
    glyph slot:"leading" shape:Mark::External
    button slot:"trailing" label:"Reset" variant:ghost size:small on_press:(move |_| format.set(Some("png")))
    option value:"png" label:"PNG"
    option value:"svg" label:"SVG"
    option value:"pdf" label:"PDF"

[play]
let format = by_role(Role::ComboBox).named("Export format");
canvas.expect_value(format.clone(), "SVG")?;
canvas.click(by_role(Role::Button).named("Reset"))?;
canvas.expect_value(format.clone(), "PNG")?;
canvas.expect_expanded(format, false)?;

[preview "Loading" tags:[stateful] matrix:themes]
select label:"Printer" value:(signal(None::<&'static str>)) loading:true
    option value:"office" label:"Office laser"
    option value:"studio" label:"Studio inkjet"

[play]
let printer = by_role(Role::ComboBox).named("Printer");
canvas.click(printer.clone())?;
canvas.expect_expanded(printer.clone(), true)?;
canvas.expect_text("Loading…")?;
canvas.expect(by_role(Role::Option).named("Studio inkjet"))?;
canvas.expect_accessible()?;

[preview "Groups and details" matrix:themes]
select label:"Blend mode" value:(signal(Some("normal")))
    option value:"normal" label:"Normal" detail:"Default"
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
canvas.expect_inside(
    by_role(Role::Option).named("Multiply"),
    by_role(Role::NamedGroup).named("Darken"),
)?;
canvas.expect_described(by_role(Role::Option).named("Multiply"), None)?;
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

[preview "With search" values(font:signal(Some("atlas"))) tags:[stateful] matrix:themes]
select label:"Font" value:font search on_change:(|_| {})
    group label:"Sans serif"
        option value:"atlas" label:"Atlas Sans"
        option value:"harbor" label:"Harbor Grotesk"
        option value:"linden" label:"Linden Sans"
        option value:"orbit" label:"Orbit"
        option value:"quarry" label:"Quarry Sans"
        option value:"tessel" label:"Tessel Sans"
        option value:"wren" label:"Wren Sans"
    separator
    group label:"Serif"
        option value:"ashby" label:"Ashby Serif"
        option value:"calder" label:"Calder Display"
        option value:"marlow" label:"Marlow"
        option value:"rowan" label:"Rowan Serif"
    separator
    group label:"Monospace"
        option value:"ledger" label:"Ledger Mono"
        option value:"tally" label:"Tally Mono"
        option value:"signal" label:"Signal Code"
        option value:"quill" label:"Quill Mono"

[play]
let font = by_role(Role::ComboBox).named("Font");
let field = by_role(Role::TextInput);
canvas.click(font.clone())?;
canvas.expect_expanded(font.clone(), true)?;
canvas.expect_focused(field.clone())?;
canvas.expect_cursor(by_role(Role::Option).named("Atlas Sans"))?;
canvas.expect_accessible()?;
canvas.type_text(field.clone(), "mono")?;
canvas.expect_cursor(by_role(Role::Option).named("Ledger Mono"))?;
canvas.expect_absent(by_role(Role::Option).named("Atlas Sans"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::Option).named("Tally Mono"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(font.clone(), false)?;
canvas.expect_value(font.clone(), "Tally Mono")?;
canvas.expect_action("on_change", 1)?;
canvas.expect_focused(font.clone())?;
canvas.click(font.clone())?;
canvas.expect_value(field.clone(), "")?;
canvas.expect_cursor(by_role(Role::Option).named("Tally Mono"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(font.clone(), false)?;
canvas.expect_value(font.clone(), "Tally Mono")?;
canvas.click(font.clone())?;
canvas.type_text(field.clone(), "marlow")?;
canvas.press(Key::Named(NamedKey::Tab))?;
canvas.expect_expanded(font.clone(), false)?;
canvas.expect_value(font.clone(), "Marlow")?;
canvas.expect_action("on_change", 2)?;
canvas.click(font.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(font.clone())?;
canvas.press(Key::Char('q'))?;
canvas.expect_expanded(font.clone(), true)?;
canvas.expect_value(field.clone(), "q")?;
canvas.type_text(field.clone(), "uill")?;
canvas.expect_cursor(by_role(Role::Option).named("Quill Mono"))?;
canvas.expect_accessible()?;

[preview "On a narrow window" viewport:240x320 tags:[stateful]]
select label:"Format" value:(signal(Some("png")))
    option value:"png" label:"PNG"
    option value:"jpg" label:"JPG"
    option value:"svg" label:"SVG"
    option value:"pdf" label:"PDF"

[play]
let format = by_role(Role::ComboBox).named("Format");
canvas.click(format.clone())?;
canvas.click(by_role(Role::Option).named("SVG"))?;
canvas.expect_value(format.clone(), "SVG")?;
canvas.expect_focused(format.clone())?;
canvas.click(format)?;
canvas.expect_toggled(by_role(Role::Option).named("SVG"), true)?;
canvas.expect_accessible()?;
