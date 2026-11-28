[logic]
use crate::{LabelPlacement, shared};
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FILL_DESCRIPTION: &str = "Used behind the chart's bars";
const FILL_ERROR: &str = "Pick a fill that stands out from the page";

[previews "Controls/Color input" layout:padded]
A field that shows a color and its hex, and opens a color picker under it to change it: the picker for a form, where one standing open would take the room of the fields around it.

[preview "Default" args(value:Color::rgba(0.15, 0.39, 0.92, 1.0)) tags:[stateful] matrix:[(mode size)]]
color_input label:"Accent" value:value alpha:true size:regular label_placement:LabelPlacement::Above label_hidden:false disabled:false on_change:(|_| {})
    toggle_item value:(Color::rgb(0.15, 0.39, 0.92)) label:"Blue"
        box width:24 height:24 radius:12 fill:#2663eb stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.13, 0.6, 0.3)) label:"Green"
        box width:24 height:24 radius:12 fill:#21994d stroke:(shared::control_border()) stroke_width:1
    toggle_item value:(Color::rgb(0.85, 0.2, 0.25)) label:"Red"
        box width:24 height:24 radius:12 fill:#d93340 stroke:(shared::control_border()) stroke_width:1

[play]
let accent = by_role(Role::ComboBox).named("Accent");
canvas.expect_value(accent.clone(), "#2663eb")?;
canvas.expect_expanded(accent.clone(), false)?;
canvas.click(accent.clone())?;
canvas.expect_expanded(accent.clone(), true)?;
canvas.click(by_role(Role::Button).named("Green"))?;
canvas.expect_value(accent.clone(), "#21994d")?;
canvas.expect_action("on_change", 1)?;
canvas.click_outside(by_role(Role::Dialog).named("Accent"))?;
canvas.expect_expanded(accent.clone(), false)?;
canvas.expect_focused(accent.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(accent.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(accent.clone(), false)?;
canvas.expect_focused(accent)?;

[preview "Open" matrix:themes]
color_input label:"Accent" value:(signal(Color::rgba(0.15, 0.39, 0.92, 0.8)))

[play]
let accent = by_role(Role::ComboBox).named("Accent");
canvas.click(accent.clone())?;
canvas.expect_expanded(accent, true)?;
canvas.expect_accessible()?;

[preview "Disabled" matrix:themes]
color_input label:"Accent" value:(signal(Color::rgba(0.15, 0.39, 0.92, 1.0))) disabled:true

[play]
canvas.expect_disabled(by_role(Role::ComboBox).named("Accent"), true)?;
canvas.expect_accessible()?;

[preview "In a field" values(fill:signal(Color::WHITE)) tags:[stateful] matrix:themes]
field description:FILL_DESCRIPTION error:(if fill.get() == Color::WHITE { Some(String::from(FILL_ERROR)) } else { None })
    color_input label:"Fill" value:fill

[play]
let fill = by_role(Role::ComboBox).named("Fill");
canvas.expect_invalid(fill.clone(), true)?;
canvas.expect_described(fill, format!("{FILL_DESCRIPTION} {FILL_ERROR}").as_str())?;
