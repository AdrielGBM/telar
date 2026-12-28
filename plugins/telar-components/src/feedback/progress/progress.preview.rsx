[logic]
use crate::shared;
use telar::preview::by_role;
use telar::{ControlSize, Role};

[previews "Feedback/Progress" layout:centered]
How far work has come: with no value, a piece of the bar moves along it. A `spinner` says the same in the room of an icon, and a `meter` how full something stands with no work going on.

[preview "Default" matrix:[(mode size) (mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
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

[preview "Following its value" signals(done:0.4f32) tags:[stateful] matrix:themes]
col gap:(shared::gap_md(ControlSize::Regular)) width:320 align:start
    progress label:"Uploading" value:done width:100%
    button label:"Upload the next file" variant:outline on_press:(move |_| done.set((done.get() + 0.2).min(1.0)))

[play]
let upload = by_role(Role::ProgressBar).named("Uploading");
canvas.expect_value(upload.clone(), 40.0)?;
canvas.click(by_role(Role::Button).named("Upload the next file"))?;
canvas.expect_value(upload, 60.0)?;

[preview "Not known how far" signals(total:None::<f32>) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
col gap:(shared::gap_md(ControlSize::Regular)) width:320 align:start
    progress label:"Downloading fonts" value:(total.get().map(|_| 2.0)) max:(total.get().unwrap_or(1.0)) format:(|done| format!("{done:.0} of 5 files")) width:100%
    button label:"Read the list" variant:outline on_press:(move |_| total.set(Some(5.0)))

[play]
let fonts = by_role(Role::ProgressBar).named("Downloading fonts");
canvas.expect(fonts.clone())?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Read the list"))?;
canvas.expect_value(fonts.clone(), 40.0)?;
canvas.expect_value(fonts, "2 of 5 files")?;
