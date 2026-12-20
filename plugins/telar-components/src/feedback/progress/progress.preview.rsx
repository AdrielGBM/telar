[logic]
use crate::shared;
use telar::preview::by_role;
use telar::{ControlSize, Role};

[previews "Feedback/Progress" layout:centered]
Use a spinner when the work cannot say how far along it is, a progress bar when it can.

[preview "Default" matrix:[(mode size) (mode tone)]]
progress label:"Progress" value:0.6 size:regular tone:accent label_hidden:false

[play]
canvas.expect_value(by_role(Role::ProgressBar).named("Progress"), 60.0)?;
canvas.expect_text("Progress")?;

[preview "In context" matrix:themes]
col gap:(shared::gap_sm(ControlSize::Regular)) width:320 pad:(shared::gap_lg(ControlSize::Regular)) fill:$theme.surface radius:(shared::radius_surface())
    row justify:between
        text "Exporting Logo.png"
        text "60%" color:$theme.muted
    progress label:"Exporting Logo.png" label_hidden value:0.6 width:100%

[play]
canvas.expect_value(by_role(Role::ProgressBar).named("Exporting Logo.png"), 60.0)?;

[preview "Right to left" dir:rtl]
progress label:"Exporting" value:0.3

[preview "Following its value" args(done:0.4f32) tags:[stateful] matrix:themes]
col gap:(shared::gap_md(ControlSize::Regular)) width:320 align:start
    progress label:"Uploading" value:done width:100%
    button label:"Upload the next file" variant:outline on_press:(move || done.set((done.get() + 0.2).min(1.0)))

[play]
let upload = by_role(Role::ProgressBar).named("Uploading");
canvas.expect_value(upload.clone(), 40.0)?;
canvas.click(by_role(Role::Button).named("Upload the next file"))?;
canvas.expect_value(upload, 60.0)?;
