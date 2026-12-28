[logic]
use crate::shared;
use telar::preview::by_role;
use telar::{ControlSize, Role};

[previews "Feedback/Spinner" layout:centered]
Work under way with nothing to say how far along it is, in the room of an icon: `progress` says it across a bar, and how far where the work knows.

[preview "Default" matrix:[(mode size) (mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
spinner label:"Spinner" size:regular tone:ink label_hidden:false

[play]
canvas.expect(by_role(Role::ProgressBar).named("Spinner"))?;
canvas.expect_text("Spinner")?;

[preview "In context" matrix:themes]
col gap:(shared::gap_md(ControlSize::Regular))
    spinner label:"Exporting Logo.png…"
    row pad_x:(shared::gap_md(ControlSize::Regular)) pad_y:(shared::gap_sm(ControlSize::Regular)) fill:$theme.ink color:$theme.surface radius:(shared::radius_item())
        spinner label:"Saving version history"

[play]
canvas.expect(by_role(Role::ProgressBar).named("Exporting Logo.png…"))?;
canvas.expect(by_role(Role::ProgressBar).named("Saving version history"))?;

[preview "A picture of the caller's"]
spinner tone:accent label:"Syncing" label_hidden
    box width:32 height:32 radius:8 stroke:$text.ink stroke_width:3

[play]
canvas.expect(by_role(Role::ProgressBar).named("Syncing"))?;
canvas.expect_no_text("Syncing")?;
