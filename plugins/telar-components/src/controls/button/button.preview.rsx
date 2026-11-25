[logic]
use crate::shared::{self, GlyphProps, Mark, glyph};
use telar::preview::by_role;
use telar::{Color, ControlSize, Key, Link, Location, NamedKey, Role, external};

[previews "Controls/Button" layout:centered]
A button acts here: it saves, duplicates, opens a dialog. One handed `to` goes somewhere instead, a call to action drawn as a button; words that go somewhere are a `link`.

[preview "Default" matrix:themes]
button label:"Button" tone:accent variant:solid size:regular

[play]
canvas.click(by_role(Role::Button).named("Button"))?;
canvas.expect_action("on_press", 1)?;
canvas.click_outside(by_role(Role::Button))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Button"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_action("on_press", 3)?;
canvas.click_outside(by_role(Role::Button))?;

[preview "Tones and variants" viewport:140x56 matrix:(mode variant tone)]
button label:"Button" tone:accent variant:solid

[preview "Focused" viewport:140x56 matrix:(mode variant)]
button label:"Button" variant:solid

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Button"))?;

[preview "Sizes" matrix:themes]
row align:center gap:(shared::gap_md(ControlSize::Regular))
    button label:"Export" size:small
    button label:"Export" size:regular
    button label:"Export" size:large

[preview "Custom color" values(brand:Tone::Color(Color::rgb(0.49, 0.23, 0.93))) matrix:themes]
row gap:(shared::gap_md(ControlSize::Regular))
    button label:"Share" tone:brand variant:solid
    button label:"Share" tone:brand variant:soft
    button label:"Share" tone:brand variant:outline
    button label:"Share" tone:brand variant:ghost

[preview "Leading and trailing" matrix:themes]
row align:center gap:(shared::gap_md(ControlSize::Regular))
    button label:"Find layers" variant:soft
        glyph slot:"leading" shape:Mark::Search
    button label:"Group selection" tone:neutral variant:outline
        kbd slot:"trailing" chord:"Mod+G"
    button label:"Copy as CSS" tone:ink variant:ghost
        glyph slot:"trailing" shape:Mark::External

[preview "Loading" args(exporting:true) tags:[stateful] matrix:themes]
button label:"Export" loading:exporting

[play]
canvas.click(by_role(Role::Button).named("Export"))?;
canvas.click_outside(by_role(Role::Button))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Export"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_press", 0)?;
canvas.click_outside(by_role(Role::Button))?;

[preview "Disabled" matrix:themes]
row gap:(shared::gap_md(ControlSize::Regular))
    button label:"Export" variant:solid disabled
    button label:"Export" variant:soft disabled
    button label:"Export" variant:outline disabled
    button label:"Export" variant:ghost disabled

[play]
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_press", 0)?;
canvas.expect_accessible()?;

[preview "Duplicating layers" args(copies:0) tags:[stateful]]
col align:center gap:(shared::gap_md(ControlSize::Regular))
    button label:"Duplicate" variant:soft on_press:(move || copies.set(copies.get() + 1))
    text "Copies of Frame 1: {$copies}"

[play]
canvas.click(by_role(Role::Button).named("Duplicate"))?;
canvas.expect_text("Copies of Frame 1: 1")?;
canvas.click_outside(by_role(Role::Button))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Duplicate"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Copies of Frame 1: 2")?;
canvas.click_outside(by_role(Role::Button))?;

[preview "Icon" matrix:themes]
row align:center gap:(shared::gap_md(ControlSize::Regular))
    button label:"Search layers" icon:"lucide:search" shortcut:"Mod+K" variant:ghost tone:ink
    button label:"Duplicate" icon:"lucide:copy" variant:soft
    button label:"Group selection" icon:"lucide:plus" size:small variant:outline tone:neutral

[play]
canvas.click(by_role(Role::Button).named("Search layers"))?;
canvas.expect_action("on_press", 1)?;
canvas.click_outside(by_role(Role::Button).named("Search layers"))?;

[preview "Toggle" args(snapping:false rulers:true) tags:[stateful]]
row align:center gap:(shared::gap_md(ControlSize::Regular))
    button label:"Snap to grid" icon:"lucide:grid-3x3" variant:ghost tone:ink selected:snapping
    button label:"Show rulers" variant:outline tone:neutral selected:rulers

[play]
let snap = by_role(Role::Button).named("Snap to grid");
canvas.click(snap.clone())?;
canvas.expect_toggled(snap.clone(), true)?;
canvas.click(snap.clone())?;
canvas.expect_toggled(snap, false)?;
canvas.expect_action("on_press", 2)?;

[preview "Shortcut"]
button label:"Rename layer" shortcut:"F2" variant:soft

[play]
canvas.hover(by_role(Role::Button).named("Rename layer"))?;
canvas.advance(std::time::Duration::from_secs(1))?;
canvas.expect_text("F2")?;

[preview "Going somewhere" matrix:themes]
row align:center gap:(shared::gap_md(ControlSize::Regular))
    button label:"Read the guide" variant:solid to:(Location::root().segment("guide"))
    button label:"View the source" variant:outline tone:neutral to:(external("https://example.com/telar"))

[play]
let guide = by_role(Role::Link(Link::default())).named("Read the guide");
let source = by_role(Role::Link(Link::default())).named("View the source (external link)");
canvas.click(guide)?;
canvas.expect_followed(Location::root().segment("guide"))?;
canvas.click(source.clone())?;
canvas.expect_followed(external("https://example.com/telar"))?;
canvas.click_outside(source)?;
