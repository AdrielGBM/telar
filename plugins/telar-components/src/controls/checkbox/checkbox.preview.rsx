[logic]
use crate::LabelPlacement;
use crate::shared;
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Key, NamedKey, Role, Toggled};

const LAYERS: [&str; 3] = ["Frame 1", "Logo", "Background"];

fn every(layers: &[bool; 3]) -> bool {
    layers.iter().all(|on| *on)
}

fn some_but_not_all(layers: &[bool; 3]) -> bool {
    layers.contains(&true) && !every(layers)
}

[previews "Controls/Checkbox" layout:centered]
A checkbox turns one choice on or off among others confirmed together; use a `switch` for a setting that applies at once.

[preview "Default" signals(selected:false) matrix:[(mode size) (mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
checkbox label:"Checkbox" selected:selected tone:accent size:regular label_hidden:false indeterminate:false disabled:false on_toggle:(|_| {})

[play]
let checkbox = by_role(Role::CheckBox).named("Checkbox");
canvas.expect_toggled(checkbox.clone(), false)?;
canvas.click(checkbox.clone())?;
canvas.expect_toggled(checkbox.clone(), true)?;
canvas.click_outside(checkbox.clone())?;
canvas.tab()?;
canvas.expect_focused(checkbox.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(checkbox.clone(), false)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(checkbox.clone(), true)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(checkbox.clone(), false)?;
canvas.expect_action("on_toggle", 4)?;
canvas.click_outside(checkbox)?;

[preview "Disabled" matrix:themes]
checkbox label:"Checkbox" selected:(signal(true)) disabled:true on_toggle:(|_| {})

[play]
let checkbox = by_role(Role::CheckBox).named("Checkbox");
canvas.expect_disabled(checkbox.clone(), true)?;
canvas.expect_toggled(checkbox, true)?;
canvas.expect_action("on_toggle", 0)?;
canvas.expect_accessible()?;

[preview "Preferences" signals(snapping:true rulers:false guides:true) tags:[stateful] matrix:themes]
col gap:(shared::gap_sm(ControlSize::Regular))
    checkbox label:"Snap to grid" selected:snapping
    checkbox label:"Show rulers" selected:rulers
    checkbox label:"Show guides" selected:guides

[play]
let rulers = by_role(Role::CheckBox).named("Show rulers");
canvas.expect_toggled(by_role(Role::CheckBox).named("Snap to grid"), true)?;
canvas.expect_toggled(rulers.clone(), false)?;
canvas.click(rulers.clone())?;
canvas.expect_toggled(rulers, true)?;

[preview "Indeterminate" matrix:themes]
checkbox label:"Export all layers" indeterminate:true on_toggle:(|_| {})

[play]
let all = by_role(Role::CheckBox).named("Export all layers");
canvas.expect_toggled(all.clone(), Toggled::Mixed)?;
canvas.click(all.clone())?;
canvas.expect_action("on_toggle", 1)?;
canvas.expect_toggled(all, Toggled::Mixed)?;

[preview "Selecting layers" args(layers:signal([true, false, false])) tags:[stateful] matrix:themes]
col gap:(shared::gap_sm(ControlSize::Regular))
    row align:center gap:(shared::gap_md(ControlSize::Regular))
        checkbox label:"Select all" label_hidden selected:(layers.bind(|layers| every(layers), |layers, on| *layers = [on; LAYERS.len()])) indeterminate:(layers.with(some_but_not_all))
        text "Layer" color:$theme.muted
    for (index, name) in LAYERS.into_iter().enumerate()
        row align:center gap:(shared::gap_md(ControlSize::Regular))
            checkbox label:"Select {name}" label_hidden selected:(layers.bind(move |layers| layers[index], move |layers, on| layers[index] = on))
            text "{name}"

[play]
let all = by_role(Role::CheckBox).named("Select all");
let frame = by_role(Role::CheckBox).named("Select Frame 1");
let logo = by_role(Role::CheckBox).named("Select Logo");
let background = by_role(Role::CheckBox).named("Select Background");
canvas.expect_no_text("Select all")?;
canvas.expect_toggled(all.clone(), Toggled::Mixed)?;
canvas.expect_toggled(frame.clone(), true)?;
canvas.click(all.clone())?;
canvas.expect_toggled(all.clone(), true)?;
canvas.expect_toggled(logo.clone(), true)?;
canvas.expect_toggled(background.clone(), true)?;
canvas.click(logo.clone())?;
canvas.expect_toggled(all.clone(), Toggled::Mixed)?;
canvas.click(logo.clone())?;
canvas.expect_toggled(all.clone(), true)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(logo.clone(), false)?;
canvas.expect_toggled(all.clone(), Toggled::Mixed)?;
canvas.tab_back()?;
canvas.tab_back()?;
canvas.expect_focused(all.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(all.clone(), true)?;
canvas.expect_toggled(logo.clone(), true)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(all.clone(), false)?;
canvas.expect_toggled(frame.clone(), false)?;
canvas.expect_toggled(background.clone(), false)?;
canvas.click(background.clone())?;
canvas.expect_toggled(all.clone(), Toggled::Mixed)?;
canvas.click(frame)?;
canvas.click(logo)?;
canvas.expect_toggled(all, true)?;
canvas.expect(by_text("Background"))?;

[preview "Bound" signals(rulers:false) tags:[stateful]]
col gap:(shared::gap_md(ControlSize::Regular))
    checkbox label:"Show rulers" selected:rulers
    text "Rulers shown: {$rulers}"

[play]
canvas.expect_text("Rulers shown: false")?;
canvas.click(by_role(Role::CheckBox).named("Show rulers"))?;
canvas.expect_text("Rulers shown: true")?;

[preview "With a description" matrix:themes]
checkbox label:"Export hidden layers" description:"Layers turned off on the canvas are written to the file, still hidden" selected:(signal(false)) width:280

[play]
let hidden = by_role(Role::CheckBox).named("Export hidden layers");
canvas.expect_described(
    hidden.clone(),
    "Layers turned off on the canvas are written to the file, still hidden",
)?;
canvas.click(hidden.clone())?;
canvas.expect_toggled(hidden, true)?;

[preview "Label above" matrix:themes]
checkbox label:"Hidden layers" label_placement:(LabelPlacement::Above) selected:(signal(true))

[play]
let control = by_role(Role::CheckBox).named("Hidden layers");
canvas.click(by_role(Role::Label).named("Hidden layers"))?;
canvas.expect_toggled(control.clone(), false)?;
canvas.click(control.clone())?;
canvas.expect_toggled(control, true)?;
