[logic]
use crate::{LabelColumn, LabelPlacement, metrics};
use telar::preview::by_role;
use telar::{ControlSize, Key, NamedKey, Role};

const LAYERS: [&str; 3] = ["Frame 1", "Logo", "Background"];
const NONE_CHOSEN: &str = "Choose at least one layer to export";
const REQUIRED_AND_NONE_CHOSEN: &str = "Required. Choose at least one layer to export";

fn none_chosen(layers: &Vec<&'static str>) -> Option<String> {
    layers.is_empty().then(|| String::from(NONE_CHOSEN))
}

fn some_chosen(layers: &Vec<&'static str>) -> bool {
    !layers.is_empty() && layers.len() < LAYERS.len()
}

[previews "Forms/Field group" layout:centered]
A field group gives a set of controls one name, drawn as a legend over them: the choices a person makes together, as which guides show or which layers export. A message about the choice as a whole, such as "Choose at least one", is the group's error; one about a single control is that control's `field`.

[preview "Default" args(size:ControlSize::Regular) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
field_group label:"Field group" orientation:vertical size:size label_hidden:false required:false disabled:false
    checkbox label:"First" size:size
    checkbox label:"Second" size:size

[play]
canvas.expect(by_role(Role::NamedGroup).named("Field group"))?;
canvas.expect_text("Field group")?;
canvas.expect_absent(by_role(Role::Label).named("Field group"))?;

[preview "Disabled" matrix:themes]
field_group label:"Show on canvas" disabled
    checkbox label:"Rulers" selected:(signal(true)) on_toggle:(|_| {})
    checkbox label:"Guides" on_toggle:(|_| {})

[play]
canvas.expect_disabled(by_role(Role::CheckBox).named("Rulers"), true)?;
canvas.expect_disabled(by_role(Role::CheckBox).named("Guides"), true)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_action("on_toggle", 0)?;
canvas.expect_toggled(by_role(Role::CheckBox).named("Rulers"), true)?;
canvas.expect_accessible()?;

[preview "Show on canvas" matrix:themes]
field_group label:"Show on canvas" description:"Drawn over the canvas while you edit"
    checkbox label:"Rulers" selected:(signal(true))
    checkbox label:"Guides" selected:(signal(true))
    checkbox label:"Grid"

[play]
let group = by_role(Role::NamedGroup).named("Show on canvas");
let grid = by_role(Role::CheckBox).named("Grid");
canvas.expect_described(group.clone(), "Drawn over the canvas while you edit")?;
canvas.expect_invalid(group, false)?;
canvas.expect_described(grid.clone(), None)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::CheckBox).named("Rulers"))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(grid.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(grid, true)?;

[preview "Horizontal" matrix:themes]
field_group label:"Show on canvas" orientation:horizontal
    checkbox label:"Rulers" selected:(signal(true))
    checkbox label:"Guides"
    checkbox label:"Grid"

[play]
canvas.expect(by_role(Role::NamedGroup).named("Show on canvas"))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::CheckBox).named("Guides"))?;

[preview "With fields" matrix:themes]
field_group label:"Snapping"
    field description:"Objects snap to the 8 px grid as you move them"
        checkbox label:"Snap to grid" selected:(signal(true))
    field description:"Edges snap to the objects around them"
        checkbox label:"Snap to objects"

[play]
canvas.expect(by_role(Role::NamedGroup).named("Snapping"))?;
canvas.expect_described(
    by_role(Role::CheckBox).named("Snap to grid"),
    "Objects snap to the 8 px grid as you move them",
)?;
canvas.expect_described(
    by_role(Role::CheckBox).named("Snap to objects"),
    "Edges snap to the objects around them",
)?;

[preview "Choose at least one" args(layers:signal(Vec::<&'static str>::new())) tags:[stateful] matrix:themes]
field_group label:"Export" required error:(layers.with(none_chosen))
    checkbox label:"All layers" indeterminate:(layers.with(some_chosen))
            selected:(layers.bind(|layers| layers.len() == LAYERS.len(), |layers, on| *layers = if on { LAYERS.to_vec() } else { Vec::new() }))
    for index in 0..LAYERS.len()
        checkbox label:"{LAYERS[index]}" selected:(layers.holds(LAYERS[index]))

[play]
let group = by_role(Role::NamedGroup).named("Export");
let logo = by_role(Role::CheckBox).named("Logo");
canvas.expect_required(group.clone(), false)?;
canvas.expect_invalid(group.clone(), true)?;
canvas.expect_described(group.clone(), REQUIRED_AND_NONE_CHOSEN)?;
canvas.expect_required(by_role(Role::CheckBox).named("Frame 1"), false)?;
canvas.expect_text(NONE_CHOSEN)?;
canvas.click(logo.clone())?;
canvas.expect_invalid(group.clone(), false)?;
canvas.expect_described(group.clone(), "Required.")?;
canvas.expect_no_text(NONE_CHOSEN)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(logo.clone(), false)?;
canvas.expect_invalid(group.clone(), true)?;
canvas.expect_focused(logo.clone())?;
let all = by_role(Role::CheckBox).named("All layers");
canvas.click(all.clone())?;
canvas.expect_toggled(logo, true)?;
canvas.expect_toggled(by_role(Role::CheckBox).named("Background"), true)?;
canvas.expect_invalid(group, false)?;

[preview "Nested" matrix:themes]
field_group label:"Export"
    checkbox label:"Include hidden layers"
    field_group label:"Formats" orientation:horizontal
        checkbox label:"PNG" selected:(signal(true))
        checkbox label:"SVG"
        checkbox label:"PDF"

[play]
canvas.expect(by_role(Role::NamedGroup).named("Export"))?;
canvas.expect(by_role(Role::NamedGroup).named("Formats"))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::CheckBox).named("PNG"))?;

[preview "Labels beside" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
field_group label:"Export"
    field description:"Where the file is written"
        text_input label:"File name" label_placement:(LabelPlacement::Beside) value:(signal(String::from("Logo")))
    number_input label:"Scale" label_placement:(LabelPlacement::Beside) value:(signal(2.0))
    select label:"Format" label_placement:(LabelPlacement::Beside) value:(signal(Some("png")))
        option value:"png" label:"PNG"
        option value:"svg" label:"SVG"
    text_input label:"Webhook" label_placement:(LabelPlacement::Beside) placeholder:"https://"
        tag label:"Recommended" slot:"label_note"

[play]
canvas.expect(by_role(Role::TextInput).named("File name"))?;
canvas.expect(by_role(Role::SpinButton).named("Scale"))?;
canvas.expect(by_role(Role::ComboBox).named("Format"))?;
canvas.expect_described(by_role(Role::TextInput).named("Webhook"), "Recommended")?;
canvas.expect_described(
    by_role(Role::TextInput).named("File name"),
    "Where the file is written",
)?;
let format = by_role(Role::ComboBox).named("Format");
canvas.click(by_role(Role::Label).named("Format"))?;
canvas.expect_focused(format.clone())?;
canvas.expect_expanded(format.clone(), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(format.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
let scale = by_role(Role::SpinButton).named("Scale");
canvas.click(by_role(Role::Label).named("Scale"))?;
canvas.expect_focused(scale.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(scale.clone(), 3.0)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(scale, 2.0)?;
let webhook = by_role(Role::TextInput).named("Webhook");
canvas.click(by_role(Role::Label).named("Webhook"))?;
canvas.expect_focused(webhook.clone())?;
canvas.press(Key::Char('h'))?;
canvas.expect_value(webhook.clone(), "h")?;
canvas.press(Key::Named(NamedKey::Backspace))?;
let name = by_role(Role::TextInput).named("File name");
canvas.click(by_role(Role::Label).named("File name"))?;
canvas.expect_focused(name.clone())?;
canvas.click_outside(name)?;

[preview "Switches with labels beside" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
field_group label:"Export"
    select label:"Format" label_placement:(LabelPlacement::Beside) value:(signal(Some("png")))
        option value:"png" label:"PNG"
        option value:"svg" label:"SVG"
    switch label:"Embed the color profile" label_placement:(LabelPlacement::Beside) selected:(signal(true))
    field required error:(None)
        checkbox label:"Hidden layers" label_placement:(LabelPlacement::Beside) description:"Drawn as if they were shown"

[play]
let profile = by_role(Role::Switch).named("Embed the color profile");
let hidden = by_role(Role::CheckBox).named("Hidden layers");
canvas.expect_required(hidden.clone(), true)?;
canvas.expect_described(hidden.clone(), "Drawn as if they were shown")?;
canvas.click(by_role(Role::Label).named("Embed the color profile"))?;
canvas.expect_toggled(profile.clone(), false)?;
canvas.click(profile.clone())?;
canvas.expect_toggled(profile, true)?;
canvas.click(by_role(Role::Label).named("Hidden layers"))?;
canvas.expect_toggled(hidden.clone(), true)?;
canvas.click(hidden.clone())?;
canvas.expect_toggled(hidden, false)?;

[preview "Groups sharing a label column" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:(metrics::gap_lg(ControlSize::Regular)) width:420
    let column = LabelColumn::new()
    field_group label:"Canvas" label_column:column
        number_input label:"Grid" label_placement:(LabelPlacement::Beside) value:(signal(8.0))
        switch label:"Snap to it" label_placement:(LabelPlacement::Beside) selected:(signal(true))
    field_group label:"Export" label_column:column
        select label:"Format" label_placement:(LabelPlacement::Beside) value:(signal(Some("png")))
            option value:"png" label:"PNG"
            option value:"svg" label:"SVG"
        switch label:"Embed the color profile" label_placement:(LabelPlacement::Beside) selected:(signal(true))

[play]
canvas.expect(by_role(Role::NamedGroup).named("Canvas"))?;
canvas.expect(by_role(Role::SpinButton).named("Grid"))?;
canvas.expect(by_role(Role::NamedGroup).named("Export"))?;
canvas.expect(by_role(Role::Switch).named("Embed the color profile"))?;
canvas.expect_accessible()?;
