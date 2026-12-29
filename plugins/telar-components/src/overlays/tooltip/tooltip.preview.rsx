[logic]
use std::time::Duration;

use crate::HoverTokens;
use telar::preview::{by_role, by_text};
use telar::{Align, Role, Side, keys};

[previews "Overlays/Tooltip" layout:centered]
A hint beside a control: its name, the keys that do the same and a sentence on what it does, shown once the pointer rests on the control and at once while the keyboard is on it.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
tooltip text:"Tooltip" shortcut:(Some(keys!("Mod+D"))) description:"A sentence on what the control does." side:Side::Below align:Align::Center size:regular
    button label:"Button"

[play]
let sentence = by_text("A sentence on what the control does.");
let open_delay = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(by_role(Role::Button).named("Button"))?;
canvas.expect_absent(sentence.clone())?;
canvas.advance(open_delay)?;
canvas.expect(sentence)?;

[preview "Along a toolbar" matrix:themes]
row gap:8
    tooltip shortcut:(Some(keys!("V"))) description:"Moves the selected layers."
        button label:"Move" tone:ink variant:ghost
    tooltip shortcut:(Some(keys!("K"))) description:"Scales the selected layers."
        button label:"Scale" tone:ink variant:ghost
    tooltip shortcut:(Some(keys!("R"))) description:"Rotates the selected layers."
        button label:"Rotate" tone:ink variant:ghost

[play]
let open_delay = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(by_role(Role::Button).named("Move"))?;
canvas.advance(open_delay)?;
canvas.expect(by_text("Moves the selected layers."))?;
canvas.hover(by_role(Role::Button).named("Scale"))?;
canvas.expect(by_text("Scales the selected layers."))?;
canvas.expect_absent(by_text("Moves the selected layers."))?;
canvas.hover(by_role(Role::Button).named("Rotate"))?;
canvas.expect(by_text("Rotates the selected layers."))?;

[preview "Beside, from its start" matrix:themes]
tooltip text:"Layer opacity" description:"How much of what lies under the layer shows through it." side:Side::End align:Align::Start
    button label:"Opacity" tone:ink variant:outline

[play]
let open_delay = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(by_role(Role::Button).named("Opacity"))?;
canvas.advance(open_delay)?;
canvas.expect(by_text(
    "How much of what lies under the layer shows through it.",
))?;

[preview "Its own wait"]
tooltip shortcut:(Some(keys!("Mod+E"))) description:"Saves the selection as a file." open_delay:(Duration::from_millis(1200))
    button label:"Export" tone:ink variant:outline

[play]
let sentence = by_text("Saves the selection as a file.");
let theme_wait = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(by_role(Role::Button).named("Export"))?;
canvas.advance(theme_wait)?;
canvas.expect_absent(sentence.clone())?;
canvas.advance(Duration::from_millis(1200).saturating_sub(theme_wait))?;
canvas.expect(sentence)?;

[preview "Held back" signals(words_shown:true) tags:[stateful]]
row gap:8 align:center
    tooltip text:"Export" names_trigger disabled:$words_shown
        button label:(if $words_shown { "Export" } else { "E" }) tone:ink variant:outline
    switch label:"Words on buttons" selected:words_shown

[play]
let open_delay = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(by_role(Role::Button).named("Export"))?;
canvas.advance(open_delay)?;
canvas.expect(by_text("Export"))?;
canvas.click(by_role(Role::Switch).named("Words on buttons"))?;
canvas.expect_no_text("Export")?;
canvas.hover(by_role(Role::Button).named("E"))?;
canvas.advance(open_delay)?;
canvas.expect_text("Export")?;
