[logic]
use telar::preview::by_role;
use telar::{ControlSize, Role, Tone};

[previews "Feedback/Meter" layout:centered]
How full something stands with no work going on, a disk, a battery, a quota: `progress` is for work that comes to an end.

[preview "Default" matrix:[(mode size) (mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
meter label:"Storage" value:0.6 size:regular tone:accent label_hidden:false

[play]
canvas.expect_value(by_role(Role::Meter).named("Storage"), 60.0)?;
canvas.expect_text("Storage")?;
canvas.expect_accessible()?;

[preview "In its own units" signals(used:96.0f32) tags:[stateful] matrix:themes]
col gap:12 width:320 align:start
    meter label:"Disk" value:used max:128.0 format:(|used| format!("{used:.0} of 128 GB")) tone:(if used.get() > 110.0 { Tone::Danger } else { Tone::Accent }) width:100%
    button label:"Copy the archive" variant:outline on_press:(move |_| used.update(|used| *used += 16.0))

[play]
let disk = by_role(Role::Meter).named("Disk");
canvas.expect_value(disk.clone(), 75.0)?;
canvas.expect_value(disk.clone(), "96 of 128 GB")?;
canvas.click(by_role(Role::Button).named("Copy the archive"))?;
canvas.expect_value(disk, 87.5)?;
canvas.expect_accessible()?;
