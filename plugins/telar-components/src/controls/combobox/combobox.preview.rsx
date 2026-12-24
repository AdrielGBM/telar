[logic]
use crate::Mark;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const PRESET_ERROR: &str = "Choose a preset to export with";

[previews "Controls/Combobox" layout:centered props:(ComboboxProps<&'static str>)]
A field typed into that narrows a list of choices as it is typed, the keyboard staying in the field while the arrows walk the list. Its choices are `option`s, as a `select`'s are, in `group`s under a heading and with `separator`s between them; what it holds is always one of them, unless `on_create` lets what was typed become one. Bound to a `Selection::Many`, it keeps several, drawn as tags before the text. A reader hears a combobox typed into that opens a list box, and the row the cursor rests on.

[preview "Default" values(font:signal(Some("atlas"))) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
combobox label:"Combobox" selection:font placeholder:"Search typefaces" size:regular on_change:(|_| {})
    option value:"atlas" label:"Atlas Sans"
    option value:"harbor" label:"Harbor Grotesk"
    option value:"calder" label:"Calder Display"
    option value:"marlow" label:"Marlow"
    option value:"ledger" label:"Ledger Mono"
    option value:"tally" label:"Tally Mono"

[play]
let combobox = by_role(Role::EditableComboBox).named("Combobox");
canvas.click(by_role(Role::Label).named("Combobox"))?;
canvas.expect_focused(combobox.clone())?;
canvas.expect_expanded(combobox.clone(), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(combobox.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_value(combobox.clone(), "Atlas Sans")?;
canvas.expect_expanded(combobox.clone(), false)?;
canvas.click(combobox.clone())?;
canvas.expect_expanded(combobox.clone(), true)?;
canvas.expect_cursor(by_role(Role::Option).named("Atlas Sans"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(combobox.clone(), false)?;
canvas.press(Key::Named(NamedKey::End))?;
for _ in "Atlas Sans".chars() {
    canvas.press(Key::Named(NamedKey::Backspace))?;
}
canvas.type_text(combobox.clone(), "mono")?;
canvas.expect_expanded(combobox.clone(), true)?;
canvas.expect_cursor(by_role(Role::Option).named("Ledger Mono"))?;
canvas.expect_absent(by_role(Role::Option).named("Marlow"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::Option).named("Tally Mono"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(combobox.clone(), "Tally Mono")?;
canvas.expect_expanded(combobox.clone(), false)?;
canvas.expect_action("on_change", 1)?;
canvas.expect_focused(combobox.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_toggled(by_role(Role::Option).named("Tally Mono"), true)?;
canvas.expect_accessible()?;

[preview "Multiple" values(tags:signal(vec!["hero", "draft", "locked"])) tags:[stateful] matrix:themes]
combobox label:"Layer tags" selection:tags placeholder:"Add a tag" on_change:(|_| {})
    option value:"hero" label:"Hero"
    option value:"draft" label:"Draft"
    option value:"locked" label:"Locked"
    option value:"export" label:"Export"
    option value:"review" label:"Needs review"

[play]
let layer_tags = by_role(Role::EditableComboBox).named("Layer tags");
canvas.expect(by_role(Role::Button).named("Remove Hero"))?;
canvas.expect(by_role(Role::Button).named("Remove Draft"))?;
canvas.expect(by_role(Role::Button).named("Remove Locked"))?;
canvas.type_text(layer_tags.clone(), "exp")?;
canvas.expect_cursor(by_role(Role::Option).named("Export"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(layer_tags.clone(), true)?;
canvas.expect_value(layer_tags.clone(), "")?;
canvas.expect(by_role(Role::Button).named("Remove Export"))?;
canvas.click(by_role(Role::Button).named("Remove Hero"))?;
canvas.expect_absent(by_role(Role::Button).named("Remove Hero"))?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_absent(by_role(Role::Button).named("Remove Export"))?;
canvas.expect_action("on_change", 3)?;
canvas.click_outside(layer_tags.clone())?;
canvas.expect_expanded(layer_tags.clone(), false)?;
canvas.click(layer_tags.clone())?;
canvas.expect_toggled(by_role(Role::Option).named("Draft"), true)?;
canvas.expect_toggled(by_role(Role::Option).named("Locked"), true)?;
canvas.expect_toggled(by_role(Role::Option).named("Hero"), false)?;
canvas.expect_accessible()?;

[preview "Many chosen" values(tags:signal(vec!["hero", "draft", "locked", "export", "review"])) tags:[stateful] matrix:themes]
combobox label:"Layer tags" selection:tags placeholder:"Add a tag"
    option value:"hero" label:"Hero"
    option value:"draft" label:"Draft"
    option value:"locked" label:"Locked"
    option value:"export" label:"Export"
    option value:"review" label:"Needs review"

[preview "Creatable" values(swatches:signal(vec![String::from("Ember"), String::from("Harbor Blue"), String::from("Moss")]), swatch:signal(Some(String::from("Moss")))) tags:[stateful] matrix:themes props:(ComboboxProps<String>)]
combobox label:"Swatch" selection:swatch on_create:(move |name: String| { swatches.update(|swatches| swatches.push(name.clone())); swatch.set(Some(name)); })
    for name in swatches.get() key name.clone()
        option value:name.clone() label:name.clone()

[play]
let chosen = by_role(Role::EditableComboBox).named("Swatch");
canvas.click(chosen.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
for _ in "Moss".chars() {
    canvas.press(Key::Named(NamedKey::Backspace))?;
}
canvas.type_text(chosen.clone(), "Dune Sand")?;
canvas.expect_cursor(by_role(Role::Option).named("Create “Dune Sand”"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(chosen.clone(), "Dune Sand")?;
canvas.expect_action("on_create", 1)?;
canvas.click(chosen.clone())?;
canvas.expect_toggled(by_role(Role::Option).named("Dune Sand"), true)?;
canvas.expect_accessible()?;

[preview "Loading" values(loading:signal(true)) tags:[stateful] matrix:themes]
combobox label:"Font family" placeholder:"Search the library" loading:loading on_query:(|_| {})
    option value:"atlas" label:"Atlas Sans"
    option value:"atlas_condensed" label:"Atlas Sans Condensed"
    option value:"calder" label:"Calder Display"

[play]
let family = by_role(Role::EditableComboBox).named("Font family");
canvas.type_text(family.clone(), "atlas")?;
canvas.expect_action("on_query", 5)?;
canvas.expect_expanded(family.clone(), true)?;
canvas.expect_text("Loading…")?;
canvas.expect(by_role(Role::Option).named("Atlas Sans Condensed"))?;
canvas.expect_accessible()?;

[preview "Groups and a leading icon" values(preset:signal(Some("png_2x"))) tags:[stateful] matrix:themes]
combobox label:"Export preset" selection:preset on_clear:(|| {})
    glyph slot:"leading" shape:Mark::Search
    group label:"Raster"
        option value:"png_1x" label:"PNG 1x" detail:"72 dpi"
        option value:"png_2x" label:"PNG 2x" detail:"144 dpi"
        option value:"webp" label:"WebP" keywords:(vec![String::from("web")])
    separator
    group label:"Vector"
        option value:"svg" label:"SVG"
        option value:"pdf" label:"PDF" detail:"Print"
        option value:"eps" label:"EPS" disabled

[play]
let chosen = by_role(Role::EditableComboBox).named("Export preset");
canvas.click(chosen.clone())?;
canvas.expect_text("Raster")?;
canvas.expect_inside(
    by_role(Role::Option).named("PNG 1x"),
    by_role(Role::NamedGroup).named("Raster"),
)?;
canvas.expect_described(by_role(Role::Option).named("PNG 1x"), "72 dpi")?;
canvas.expect_disabled(by_role(Role::Option).named("EPS"), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.expect_value(chosen.clone(), "")?;
canvas.expect_action("on_clear", 1)?;
canvas.type_text(chosen.clone(), "vector")?;
canvas.expect_cursor(by_role(Role::Option).named("SVG"))?;
canvas.expect_text("Vector")?;
canvas.expect_accessible()?;

[preview "Leading and trailing" values(font:signal(Some("calder"))) tags:[stateful] matrix:themes]
combobox label:"Heading font" selection:font
    glyph slot:"leading" shape:Mark::Search
    button slot:"trailing" label:"Reset" variant:ghost size:small on_press:(move |_| font.set(Some("atlas")))
    option value:"atlas" label:"Atlas Sans"
    option value:"calder" label:"Calder Display"

[play]
let font = by_role(Role::EditableComboBox).named("Heading font");
canvas.expect_value(font.clone(), "Calder Display")?;
canvas.click(by_role(Role::Button).named("Reset"))?;
canvas.expect_value(font.clone(), "Atlas Sans")?;
canvas.expect_expanded(font, false)?;

[preview "Disabled" matrix:themes]
combobox label:"Typeface" selection:(signal(Some("marlow"))) disabled:true
    option value:"atlas" label:"Atlas Sans"
    option value:"marlow" label:"Marlow"

[play]
let typeface = by_role(Role::EditableComboBox).named("Typeface");
canvas.expect_disabled(typeface.clone(), true)?;
canvas.expect_value(typeface.clone(), "Marlow")?;
canvas.expect_expanded(typeface, false)?;
canvas.expect_accessible()?;

[preview "In a field" values(preset:signal(None::<&'static str>)) tags:[stateful] matrix:themes]
field required error:(if preset.get().is_some() { None } else { Some(String::from(PRESET_ERROR)) })
    combobox label:"Preset" selection:preset placeholder:"Search presets"
        option value:"social" label:"Social card"
        option value:"slides" label:"Slide deck"
        option value:"print" label:"Print proof"

[play]
let chosen = by_role(Role::EditableComboBox).named("Preset");
canvas.expect_required(chosen.clone(), true)?;
canvas.expect_invalid(chosen.clone(), true)?;
canvas.expect_described(chosen.clone(), PRESET_ERROR)?;
canvas.type_text(chosen.clone(), "slide")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(chosen.clone(), "Slide deck")?;
canvas.expect_invalid(chosen.clone(), false)?;
canvas.expect_no_text(PRESET_ERROR)?;
canvas.click(chosen.clone())?;
canvas.expect_expanded(chosen, true)?;
