[logic]
use crate::{LabelPlacement, shared, strings};
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FILL_DESCRIPTION: &str = "Used behind the chart's bars";
const FILL_ERROR: &str = "Pick a fill that stands out from the page";

[previews "Controls/Color picker" layout:centered]
A color picked on a saturation and brightness area, hue and opacity sliders, fields in hex, RGB or HSL, or from the swatches it holds, `toggle_item`s each holding a disc of its color.

[preview "Default" signals(value:Color::rgba(0.15, 0.39, 0.92, 1.0)) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
color_picker label:"Color picker" value:value alpha:true size:regular label_placement:LabelPlacement::Above label_hidden:false disabled:false on_change:(|_| {})
    toggle_item value:(Color::rgb(0.15, 0.39, 0.92)) label:"Blue"
        box width:24 height:24 radius:12 fill:#2663eb stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.05, 0.6, 0.6)) label:"Teal"
        box width:24 height:24 radius:12 fill:#0d9999 stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.13, 0.6, 0.3)) label:"Green"
        box width:24 height:24 radius:12 fill:#21994d stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.9, 0.55, 0.1)) label:"Orange"
        box width:24 height:24 radius:12 fill:#e68c1a stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.85, 0.2, 0.25)) label:"Red"
        box width:24 height:24 radius:12 fill:#d93340 stroke:(shared::control_border()) stroke_width:1

[play]
let [saturation, format, red, opacity] = [
    strings::SATURATION,
    strings::COLOR_FORMAT,
    strings::RED,
    strings::OPACITY,
]
.map(|key| canvas.within(|| strings::text(key)));
canvas.click(by_role(Role::Label).named("Color picker"))?;
let saturation = by_role(Role::Slider).named(saturation);
canvas.expect_focused(saturation.clone())?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(saturation, 0.0)?;
let green = by_role(Role::Button).named("Green");
canvas.click(green.clone())?;
canvas.expect_toggled(green, true)?;
canvas.expect_toggled(by_role(Role::Button).named("Blue"), false)?;
canvas.expect_action("on_change", 2)?;
canvas.click(by_role(Role::ComboBox).named(format))?;
canvas.click(by_role(Role::Option).named("RGB"))?;
canvas.expect(by_role(Role::SpinButton).named(red))?;
canvas.expect(by_role(Role::SpinButton).named(opacity))?;

[preview "Disabled" matrix:themes]
color_picker label:"Accent" value:(signal(Color::rgba(0.15, 0.39, 0.92, 1.0))) disabled:true
    toggle_item value:(Color::rgb(0.15, 0.39, 0.92)) label:"Blue"
        box width:24 height:24 radius:12 fill:#2663eb stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.13, 0.6, 0.3)) label:"Green"
        box width:24 height:24 radius:12 fill:#21994d stroke:(shared::control_border()) stroke_width:1

[play]
canvas.expect_disabled(by_role(Role::Slider).named("Hue"), true)?;
canvas.expect_disabled(by_role(Role::TextInput).named("Hex"), true)?;
canvas.expect_disabled(by_role(Role::Button).named("Green"), true)?;
canvas.expect_accessible()?;

[preview "Opaque" matrix:themes]
color_picker label:"Text color" value:(signal(Color::rgb(0.1, 0.12, 0.2))) alpha:false

[preview "In a field" args(fill:signal(Color::WHITE)) tags:[stateful] matrix:themes]
field required description:FILL_DESCRIPTION error:(if fill.get() == Color::WHITE { Some(String::from(FILL_ERROR)) } else { None })
    color_picker label:"Fill" value:fill
        toggle_item value:(Color::WHITE) label:"White"
            box width:24 height:24 radius:12 fill:#ffffff stroke:(shared::control_border()) stroke_width:1
        toggle_item value:(Color::rgb(0.15, 0.39, 0.92)) label:"Blue"
            box width:24 height:24 radius:12 fill:#2663eb stroke:(shared::control_border()) stroke_width:1
        toggle_item value:(Color::rgb(0.13, 0.6, 0.3)) label:"Green"
            box width:24 height:24 radius:12 fill:#21994d stroke:(shared::control_border()) stroke_width:1

[play]
let fill = by_role(Role::NamedGroup).named("Fill");
canvas.expect_text(shared::REQUIRED_MARK)?;
canvas.expect_invalid(fill.clone(), true)?;
canvas.expect_described(
    fill,
    format!("Required. {FILL_DESCRIPTION} {FILL_ERROR}").as_str(),
)?;
