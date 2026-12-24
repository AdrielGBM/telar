[logic]
use crate::{LabelPlacement, shared, strings};
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FILL_DESCRIPTION: &str = "Used behind the chart's bars";
const FILL_ERROR: &str = "Pick a fill that stands out from the page";

[previews "Controls/Color input" layout:padded]
A field a color is typed into as hex, that opens a color picker under it to pick one instead: the picker for a form, where one standing open would take the room of the fields around it.

[preview "Default" signals(value:Color::rgba(0.15, 0.39, 0.92, 1.0)) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
color_input label:"Color input" value:value alpha:true size:regular tone:accent label_placement:LabelPlacement::Above label_hidden:false disabled:false on_change:(|_| {})
    toggle_item value:(Color::rgb(0.15, 0.39, 0.92)) label:"Blue"
        box width:24 height:24 radius:12 fill:#2663eb stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.13, 0.6, 0.3)) label:"Green"
        box width:24 height:24 radius:12 fill:#21994d stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.85, 0.2, 0.25)) label:"Red"
        box width:24 height:24 radius:12 fill:#d93340 stroke:(shared::control_border()) stroke_width:1

[play]
let input = by_role(Role::TextInput).named("Color input");
let choose =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::CHOOSE_COLOR)));
canvas.click(by_role(Role::Label).named("Color input"))?;
canvas.expect_focused(input.clone())?;
canvas.expect_expanded(choose.clone(), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(choose.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(input.clone(), "2663eb")?;
canvas.expect_expanded(choose.clone(), false)?;
canvas.click(choose.clone())?;
canvas.expect_expanded(choose.clone(), true)?;
canvas.click(by_role(Role::Button).named("Green"))?;
canvas.expect_action("on_change", 1)?;
canvas.click_outside(by_role(Role::Dialog).named("Color input"))?;
canvas.expect_expanded(choose.clone(), false)?;
canvas.expect_value(input.clone(), "21994d")?;
canvas.expect_focused(choose.clone())?;
canvas.type_text(input.clone(), "D93340")?;
canvas.expect_action("on_change", 2)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(choose.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(choose, false)?;

[preview "Typed" args(tint:signal(Color::rgba(0.15, 0.39, 0.92, 1.0))) tags:[stateful] matrix:themes]
color_input label:"Tint" value:tint alpha:false

[play]
let tint = by_role(Role::TextInput).named("Tint");
canvas.type_text(tint.clone(), "f0x8")?;
canvas.expect_value(tint.clone(), "f08")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(tint.clone(), "ff0088")?;
canvas.type_text(tint.clone(), "12")?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(tint.clone(), "ff0088")?;
canvas.type_text(tint.clone(), "123456789")?;
canvas.expect_value(tint, "123456")?;

[preview "Open" matrix:themes]
color_input label:"Accent" value:(signal(Color::rgba(0.15, 0.39, 0.92, 0.8)))

[play]
let choose = by_role(Role::Button).named("Choose color");
canvas.click(choose.clone())?;
canvas.expect_expanded(choose, true)?;
canvas.click(by_role(Role::ComboBox).named("Format"))?;
canvas.click(by_role(Role::Option).named("RGB"))?;
canvas.expect(by_role(Role::SpinButton).named("Red"))?;
canvas.expect_accessible()?;

[preview "Disabled" matrix:themes]
color_input label:"Accent" value:(signal(Color::rgba(0.15, 0.39, 0.92, 1.0))) disabled:true

[play]
canvas.expect_disabled(by_role(Role::TextInput).named("Accent"), true)?;
canvas.expect_disabled(by_role(Role::Button).named("Choose color"), true)?;
canvas.expect_accessible()?;

[preview "In a field" args(fill:signal(Color::WHITE)) tags:[stateful] matrix:themes]
field description:FILL_DESCRIPTION error:(if fill.get() == Color::WHITE { Some(String::from(FILL_ERROR)) } else { None })
    color_input label:"Fill" value:fill

[play]
let fill = by_role(Role::TextInput).named("Fill");
canvas.expect_invalid(fill.clone(), true)?;
canvas.expect_described(fill, format!("{FILL_DESCRIPTION} {FILL_ERROR}").as_str())?;

[preview "Leading and trailing" signals(tint:Color::rgba(0.85, 0.2, 0.25, 1.0)) tags:[stateful] matrix:themes]
color_input label:"Accent" value:tint
    glyph slot:"leading" shape:Mark::Search
    button slot:"trailing" label:"Reset" variant:ghost size:small on_press:(move |_| tint.set(Color::rgba(0.15, 0.39, 0.92, 1.0)))

[play]
let hex = by_role(Role::TextInput).named("Accent");
canvas.expect_value(hex.clone(), "d93340")?;
canvas.click(by_role(Role::Button).named("Reset"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_value(hex.clone(), "2663eb")?;
canvas.expect(by_role(Role::Button).named("Choose color"))?;
