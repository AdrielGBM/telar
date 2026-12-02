[logic]
use crate::overlays::tooltip::tooltip::OPEN_DELAY;
use telar::preview::{by_role, by_text};
use telar::{AnchorAlign, Role, Side};

[previews "Overlays/Tooltip" layout:centered]
A hint beside a control: its name, the keys that do the same and a sentence on what it does, shown once the pointer rests on the control and at once while the keyboard is on it.

[preview "Default" matrix:themes]
tooltip text:"Duplicate" shortcut:"Mod+D" description:"Makes a copy of the selected layers." side:Side::Below align:AnchorAlign::Center size:regular
    button label:"Duplicate"

[play]
let sentence = by_text("Makes a copy of the selected layers.");
canvas.hover(by_role(Role::Button).named("Duplicate"))?;
canvas.expect_absent(sentence.clone())?;
canvas.advance(OPEN_DELAY)?;
canvas.expect(sentence)?;

[preview "Along a toolbar" matrix:themes]
row gap:8
    tooltip shortcut:"V" description:"Moves the selected layers."
        button label:"Move" tone:ink variant:ghost
    tooltip shortcut:"K" description:"Scales the selected layers."
        button label:"Scale" tone:ink variant:ghost
    tooltip shortcut:"R" description:"Rotates the selected layers."
        button label:"Rotate" tone:ink variant:ghost

[play]
canvas.hover(by_role(Role::Button).named("Move"))?;
canvas.advance(OPEN_DELAY)?;
canvas.expect(by_text("Moves the selected layers."))?;
canvas.hover(by_role(Role::Button).named("Scale"))?;
canvas.expect(by_text("Scales the selected layers."))?;
canvas.expect_absent(by_text("Moves the selected layers."))?;
canvas.hover(by_role(Role::Button).named("Rotate"))?;
canvas.expect(by_text("Rotates the selected layers."))?;

[preview "Beside, from its start" matrix:themes]
tooltip text:"Layer opacity" description:"How much of what lies under the layer shows through it." side:Side::End align:AnchorAlign::Start
    button label:"Opacity" tone:ink variant:outline

[play]
canvas.hover(by_role(Role::Button).named("Opacity"))?;
canvas.advance(OPEN_DELAY)?;
canvas.expect(by_text(
    "How much of what lies under the layer shows through it.",
))?;
