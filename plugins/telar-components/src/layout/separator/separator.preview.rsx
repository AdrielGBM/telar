[logic]
use crate::shared;
use telar::preview::{by_role, by_text};
use telar::{Axis, ControlSize, Role};

[previews "Layout/Separator" layout:centered]
A separator divides what is shown into parts: the groups of a menu, the sections of a panel. With words in its middle it offers a second way to the same end.

[preview "Default" values(orientation:Axis::Horizontal size:ControlSize::Regular) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
col width:240
    separator orientation:orientation size:size

[play]
canvas.expect(by_role(Role::Separator))?;

[preview "Between sections" matrix:themes]
col width:240 gap:(shared::gap_sm(ControlSize::Regular))
    text "Fill"
    separator
    text "Stroke"
    separator
    text "Effects"

[play]
canvas.expect(by_role(Role::Separator).nth(1))?;
canvas.expect(by_text("Stroke"))?;

[preview "Vertical" matrix:themes]
row height:32 align:center gap:(shared::gap_sm(ControlSize::Regular))
    button label:"Duplicate" variant:ghost tone:ink
    separator orientation:vertical
    button label:"Group selection" variant:ghost tone:ink

[play]
canvas.expect(by_role(Role::Separator))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Group selection"))?;

[preview "With words" matrix:themes]
col width:280 gap:(shared::gap_sm(ControlSize::Regular))
    button label:"Export as PNG"
    separator
        text "Or copy it as code"
    button label:"Copy as CSS" variant:outline

[play]
canvas.expect(by_text("Or copy it as code"))?;
canvas.expect_absent(by_role(Role::Separator))?;
