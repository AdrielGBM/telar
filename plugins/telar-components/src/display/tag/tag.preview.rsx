[logic]
use crate::metrics;
use telar::preview::{by_role, by_text};
use telar::{Color, ControlSize, Key, NamedKey, Role};

[previews "Display/Tag" layout:centered]

[preview "Default" matrix:[(mode size) (mode variant tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
tag label:"Tag" tone:accent variant:solid size:regular disabled:false

[preview "Statuses" args(variant:Variant::Solid) matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    tag label:"Saved" tone:success variant:variant
    tag label:"Unsaved changes" tone:warning variant:variant
    tag label:"Export failed" tone:danger variant:variant
    tag label:"Beta" tone:info variant:variant

[preview "Custom color" args(brand:Tone::Color(Color::rgb(0.49, 0.23, 0.93))) matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    tag label:"Brand" tone:brand variant:solid
    tag label:"Brand" tone:brand variant:soft
    tag label:"Brand" tone:brand variant:outline
    tag label:"Brand" tone:brand variant:ghost

[preview "Filters" signals(images:true) tags:[stateful] matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    tag label:"Images" selected:images
    tag label:"Vectors" on_toggle:(|_| {})

[play]
canvas.expect_toggled(by_role(Role::Button).named("Images"), true)?;
canvas.expect_toggled(by_role(Role::Button).named("Vectors"), false)?;
canvas.click(by_role(Role::Button).named("Vectors"))?;
canvas.expect_toggled(by_role(Role::Button).named("Vectors"), true)?;
canvas.tab_back()?;
canvas.expect_focused(by_role(Role::Button).named("Images"))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(by_role(Role::Button).named("Images"), false)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(by_role(Role::Button).named("Images"), true)?;
canvas.expect_action("on_toggle", 1)?;

[preview "Counter"]
tag label:"3" variant:solid a11y_label:"3 unread comments"

[play]
canvas.expect(by_role(Role::Label).named("3 unread comments"))?;
canvas.expect_absent(by_text("3"))?;

[preview "Leading and trailing" matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    tag label:"Saved" tone:success
        box slot:"leading" width:6 height:6 radius:3 fill:$text.ink
    tag label:"Exporting" tone:info variant:soft
        spinner slot:"leading" size:small label:"Exporting" label_hidden
    tag label:"Layers" variant:outline
        text "12" slot:"trailing" font_weight:$theme.font_weight_strong

[preview "Removable layers"]
row gap:(metrics::gap_md(ControlSize::Regular))
    for label in ["Frame 1", "Logo"]
        tag label:label
            button slot:"action" icon:(telar::icon!("lucide:x")) label:"Remove {label}" variant:ghost tone:ink on_press:(move |_| actions.log("remove", vec![label.to_string()]))

[play]
canvas.click(by_role(Role::Button).named("Remove Logo"))?;
canvas.expect_action("remove", 1)?;
canvas.tab_back()?;
canvas.expect_focused(by_role(Role::Button).named("Remove Frame 1"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("remove", 2)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_action("remove", 3)?;

[preview "Small remove buttons" matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    for label in ["Frame 1", "Logo"]
        tag label:label
            button slot:"action" icon:(telar::icon!("lucide:x")) label:"Remove {label}" size:small variant:ghost tone:ink on_press:(move |_| actions.log("remove", vec![label.to_string()]))

[play]
canvas.click(by_role(Role::Button).named("Remove Logo"))?;
canvas.expect_action("remove", 1)?;
canvas.tab_back()?;
canvas.expect_focused(by_role(Role::Button).named("Remove Frame 1"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("remove", 2)?;

[preview "Open in a new tab" matrix:themes]
tag label:"Logo.svg" tone:neutral variant:soft
    button slot:"action" icon:(telar::icon!("lucide:external-link")) label:"Open Logo.svg in a new tab" variant:ghost tone:ink on_press:(move |_| actions.log("open", Vec::new()))

[play]
canvas.click(by_role(Role::Button).named("Open Logo.svg in a new tab"))?;
canvas.expect_action("open", 1)?;

[preview "Disabled" matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    tag label:"Images" selected:(signal(true)) disabled:true
    tag label:"Draft" tone:warning variant:solid disabled:true
    tag label:"Logo" variant:outline disabled:true
        button slot:"action" icon:(telar::icon!("lucide:x")) label:"Remove Logo" variant:ghost tone:ink on_press:(move |_| actions.log("remove", vec![String::from("Logo")]))

[play]
canvas.expect_disabled(by_role(Role::Button).named("Images"), true)?;
canvas.expect_toggled(by_role(Role::Button).named("Images"), true)?;
canvas.expect_disabled(by_role(Role::Button).named("Remove Logo"), true)?;
canvas.expect_accessible()?;

[preview "Opening a menu" signals(filtered:true images:true vectors:false) tags:[stateful] matrix:themes]
menu
    tag slot:"trigger" label:"Type" variant:outline selected:filtered
    item label:"Images" selected:images
    item label:"Vectors" selected:vectors

[play]
let kind = by_role(Role::Button).named("Type");
let vectors = by_role(Role::MenuItemCheckBox).named("Vectors");
canvas.expect_expanded(kind.clone(), false)?;
canvas.click(kind.clone())?;
canvas.expect_expanded(kind.clone(), true)?;
if let Some(toggled) = canvas.find(&kind)?.toggled {
    return Err(telar::preview::PlayError::new(format!(
        "expected the filter opening the menu to be heard as no toggle, but it is {toggled:?}"
    )));
}
canvas.click(vectors.clone())?;
canvas.expect_absent(vectors.clone())?;
canvas.expect_expanded(kind.clone(), false)?;
canvas.expect_focused(kind.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItemCheckBox).named("Images"))?;
canvas.expect_toggled(vectors, true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(kind.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(kind, true)?;
canvas.expect_accessible()?;
