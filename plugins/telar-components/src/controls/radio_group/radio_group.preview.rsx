[logic]
use crate::LabelPlacement;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FORMAT_ERROR: &str = "Choose a format to export in";

[previews "Controls/Radio group" layout:centered props:(RadioGroupProps<&'static str>)]
A set of radios choosing one value among them: each radio stands for a value, and the group holds the chosen one. The group is one Tab stop: the arrows move from radio to radio and choose the one they reach, passing over a disabled one.

[preview "Default" signals(value:Some("png")) matrix:[(mode size) (mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
radio_group label:"Radio group" value:value size:regular tone:accent orientation:vertical label_placement:LabelPlacement::Above label_hidden:false disabled:false on_change:(|_| {})
    radio value:"png" label:"PNG"
    radio value:"svg" label:"SVG"
    radio value:"pdf" label:"PDF"

[play]
let png = by_role(Role::Radio).named("PNG");
canvas.click(by_role(Role::Label).named("Radio group"))?;
canvas.expect_focused(png.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(by_role(Role::Radio).named("SVG"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_toggled(png.clone(), true)?;
let svg = by_role(Role::Radio).named("SVG");
canvas.click(svg.clone())?;
canvas.expect_toggled(svg, true)?;
canvas.expect_toggled(by_role(Role::Radio).named("PNG"), false)?;
canvas.expect_action("on_change", 3)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
let pdf = by_role(Role::Radio).named("PDF");
canvas.expect_toggled(pdf.clone(), true)?;
canvas.expect_focused(pdf)?;

[preview "Disabled" matrix:themes]
radio_group label:"Format" value:(signal(Some("svg"))) disabled:true
    radio value:"png" label:"PNG"
    radio value:"svg" label:"SVG"
    radio value:"pdf" label:"PDF"

[play]
let svg = by_role(Role::Radio).named("SVG");
canvas.expect_disabled(svg.clone(), true)?;
canvas.expect_toggled(svg, true)?;
canvas.expect_accessible()?;

[preview "A disabled choice" matrix:themes]
radio_group label:"Format" value:(signal(Some("png")))
    radio value:"png" label:"PNG"
    radio value:"svg" label:"SVG" disabled:true
    radio value:"pdf" label:"PDF"

[play]
canvas.click(by_role(Role::Radio).named("PNG"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_toggled(by_role(Role::Radio).named("PDF"), true)?;
canvas.expect_disabled(by_role(Role::Radio).named("SVG"), true)?;

[preview "Horizontal" matrix:themes]
radio_group label:"Scale" value:(signal(Some("2x"))) orientation:horizontal
    radio value:"1x" label:"1×"
    radio value:"2x" label:"2×"
    radio value:"3x" label:"3×"

[preview "In a field" args(format:signal(None::<&'static str>)) tags:[stateful] matrix:themes]
field required description:"Applies to every selected frame" error:(if format.get().is_some() { None } else { Some(String::from(FORMAT_ERROR)) })
    radio_group label:"Format" value:format
        radio value:"png" label:"PNG"
        radio value:"svg" label:"SVG"
        radio value:"pdf" label:"PDF"

[play]
let group = by_role(Role::RadioGroup).named("Format");
canvas.expect_invalid(group.clone(), true)?;
canvas.expect_described(
    group,
    format!("Required. Applies to every selected frame {FORMAT_ERROR}").as_str(),
)?;
canvas.expect_toggled(by_role(Role::Radio).named("PNG"), false)?;

[preview "With descriptions" matrix:themes]
radio_group label:"Quality" value:(signal(Some("balanced"))) width:320
    radio value:"draft" label:"Draft" description:"Quick to export, for a first look"
    radio value:"balanced" label:"Balanced" description:"Sharp on screen, at a moderate file size"
    radio value:"full" label:"Full detail" description:"Every pixel kept, for print and archiving: the largest files and the slowest export"

[play]
let full = by_role(Role::Radio).named("Full detail");
canvas.expect_described(
    by_role(Role::Radio).named("Draft"),
    "Quick to export, for a first look",
)?;
canvas.expect_toggled(by_role(Role::Radio).named("Balanced"), true)?;
canvas.click(full.clone())?;
canvas.expect_toggled(full.clone(), true)?;
canvas.expect_described(
    full,
    "Every pixel kept, for print and archiving: the largest files and the slowest export",
)?;

[preview "In cards" matrix:themes]
radio_group label:"Format" value:(signal(Some("svg"))) orientation:horizontal width:560
    control_card description:"Pixels, at the scale chosen" icon:"lucide:grid-3x3" width:170
        radio value:"png" label:"PNG"
    control_card description:"Vector, scales freely" icon:"lucide:square" width:170
        radio value:"svg" label:"SVG"
    control_card description:"Pages, with fonts embedded" icon:"lucide:file-text" width:170
        radio value:"pdf" label:"PDF"

[play]
let pdf = by_role(Role::Radio).named("PDF");
canvas.click(pdf.clone())?;
canvas.expect_toggled(pdf.clone(), true)?;
canvas.expect_described(pdf.clone(), "Pages, with fonts embedded")?;
canvas.let_go();
