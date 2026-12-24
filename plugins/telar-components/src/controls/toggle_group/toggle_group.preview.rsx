[logic]
use crate::{LabelPlacement, shared};
use std::rc::Rc;
use telar::preview::by_role;
use telar::{
    BorderRadius, ControlSize, Key, NamedKey, Rect, RectStyle, Role, SurfaceAmendment,
};

const ALIGN_DESCRIPTION: &str = "Applies to every selected text layer";
const ALIGN_ERROR: &str = "Choose how the text lines up";

fn round(size: ControlSize) -> SurfaceAmendment {
    Rc::new(move |style: RectStyle, _: Rect| {
        style.with_radius(BorderRadius::all(shared::pill_radius(
            shared::control_height(size),
        )))
    })
}

[previews "Controls/Toggle group" layout:centered props:(ToggleGroupProps<&'static str>)]
A set of buttons that stay pressed, one at a time or several: each item is a button standing for a value, its words, an icon or what it holds drawn as a button's are. The group is one Tab stop: the arrows move along its items without pressing them, and Enter or Space presses the one they rest on.

[preview "Default" signals(value:Some("left")) matrix:[(mode size) (mode variant tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
toggle_group label:"Toggle group" value:value size:regular tone:accent variant:outline orientation:horizontal spacing:0.0 label_placement:LabelPlacement::Above label_hidden:false disabled:false on_toggle:(|_, _| {})
    toggle_item value:"left" label:"Left"
    toggle_item value:"center" label:"Center"
    toggle_item value:"right" label:"Right"

[play]
let left = by_role(Role::Button).named("Left");
canvas.click(by_role(Role::Label).named("Toggle group"))?;
canvas.expect_cursor(left.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(by_role(Role::Button).named("Right"))?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_cursor(left.clone())?;
canvas.expect_toggled(left, true)?;
let center = by_role(Role::Button).named("Center");
canvas.click(center.clone())?;
canvas.expect_toggled(center.clone(), true)?;
canvas.expect_toggled(by_role(Role::Button).named("Left"), false)?;
canvas.click(center.clone())?;
canvas.expect_toggled(center.clone(), false)?;
canvas.expect_action("on_toggle", 2)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(by_role(Role::Button).named("Right"), true)?;

[preview "Disabled" matrix:themes]
toggle_group label:"Align" value:(signal(Some("center"))) disabled:true
    toggle_item value:"left" label:"Left"
    toggle_item value:"center" label:"Center"
    toggle_item value:"right" label:"Right"

[play]
let center = by_role(Role::Button).named("Center");
canvas.expect_disabled(center.clone(), true)?;
canvas.expect_toggled(center, true)?;
canvas.expect_accessible()?;

[preview "Several" matrix:themes]
toggle_group label:"Text style" value:(signal(vec!["bold"]))
    toggle_item value:"bold" label:"Bold"
    toggle_item value:"italic" label:"Italic"
    toggle_item value:"underline" label:"Underline"

[play]
let (bold, italic) = (
    by_role(Role::Button).named("Bold"),
    by_role(Role::Button).named("Italic"),
);
canvas.click(italic.clone())?;
canvas.expect_toggled(italic.clone(), true)?;
canvas.expect_toggled(bold.clone(), true)?;
canvas.click(bold.clone())?;
canvas.expect_toggled(bold, false)?;
canvas.expect_toggled(italic, true)?;

[preview "Icons" matrix:themes]
toggle_group label:"Layout" value:(signal(Some("grid"))) variant:ghost tone:ink
    toggle_item value:"grid" label:"Grid" icon:"lucide:grid-3x3"
    toggle_item value:"tiles" label:"Tiles" icon:"lucide:layout-grid"
    toggle_item value:"list" label:"List" icon:"lucide:menu"

[play]
let tiles = by_role(Role::Button).named("Tiles");
canvas.click(tiles.clone())?;
canvas.expect_toggled(tiles, true)?;
canvas.expect_toggled(by_role(Role::Button).named("Grid"), false)?;

[preview "Swatches" matrix:themes]
toggle_group label:"Accent color" value:(signal(Some("primary"))) variant:ghost spacing:4.0 distribute:true item_style:(round(ControlSize::Regular)) width:240
    toggle_item value:"primary" label:"Primary"
        box width:24 height:24 radius:12 fill:$theme.primary stroke:(shared::control_border()) stroke_width:1
    toggle_item value:"info" label:"Info"
        box width:24 height:24 radius:12 fill:$theme.info stroke:(shared::control_border()) stroke_width:1
    toggle_item value:"success" label:"Success"
        box width:24 height:24 radius:12 fill:$theme.success stroke:(shared::control_border()) stroke_width:1
    toggle_item value:"warning" label:"Warning"
        box width:24 height:24 radius:12 fill:$theme.warning stroke:(shared::control_border()) stroke_width:1
    toggle_item value:"error" label:"Error"
        box width:24 height:24 radius:12 fill:$theme.error stroke:(shared::control_border()) stroke_width:1

[play]
let warning = by_role(Role::Button).named("Warning");
canvas.click(warning.clone())?;
canvas.expect_toggled(warning, true)?;
canvas.expect_toggled(by_role(Role::Button).named("Primary"), false)?;

[preview "Colors joined" matrix:themes]
toggle_group label:"Highlight" value:(signal(Some("yellow")))
    toggle_item value:"yellow" label:"Yellow"
        box width:16 height:16 radius:4 fill:#facc15 stroke:(shared::control_border()) stroke_width:1
    toggle_item value:"green" label:"Green"
        box width:16 height:16 radius:4 fill:#86efac stroke:(shared::control_border()) stroke_width:1
    toggle_item value:"pink" label:"Pink"
        box width:16 height:16 radius:4 fill:#f9a8d4 stroke:(shared::control_border()) stroke_width:1

[preview "Vertical" matrix:themes]
toggle_group label:"Align" value:(signal(Some("left"))) orientation:vertical
    toggle_item value:"left" label:"Left"
    toggle_item value:"center" label:"Center"
    toggle_item value:"right" label:"Right"

[preview "Set apart" matrix:themes]
toggle_group label:"Align" value:(signal(Some("left"))) spacing:4.0
    toggle_item value:"left" label:"Left"
    toggle_item value:"center" label:"Center"
    toggle_item value:"right" label:"Right"

[preview "In a field" args(align:signal(None::<&'static str>)) tags:[stateful] matrix:themes snapshot:both]
field required description:ALIGN_DESCRIPTION error:(if align.get().is_some() { None } else { Some(String::from(ALIGN_ERROR)) })
    toggle_group label:"Align" value:align
        tag slot:"label_note" label:"Beta" tone:info variant:soft size:small
        toggle_item value:"left" label:"Left"
        toggle_item value:"center" label:"Center"
        toggle_item value:"right" label:"Right"

[play]
let group = by_role(Role::Group).named("Align");
canvas.click(by_role(Role::Label).named("Align"))?;
canvas.expect_cursor(by_role(Role::Button).named("Left"))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(by_role(Role::Button).named("Right"))?;
canvas.expect_text(shared::REQUIRED_MARK)?;
canvas.expect_invalid(group.clone(), true)?;
canvas.expect_described(
    group.clone(),
    format!("Required. {ALIGN_DESCRIPTION} {ALIGN_ERROR} Beta").as_str(),
)?;
canvas.click(by_role(Role::Button).named("Center"))?;
canvas.expect_invalid(group.clone(), false)?;
canvas.expect_described(
    group,
    format!("Required. {ALIGN_DESCRIPTION} Beta").as_str(),
)?;
