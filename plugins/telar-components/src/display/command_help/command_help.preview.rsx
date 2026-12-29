[logic]
use crate::previews::sample::Sample;
use telar::preview::{by_role, by_text};
use telar::{AnyCommand, ControlSize, Role};

[previews "Display/Command help" layout:centered]
The shortcuts of an application, listed from the commands it declares, so none is written twice.

[preview "Default" args(size:ControlSize::Regular) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
box width:320
    command_help commands:(AnyCommand::all_of::<Sample>()) size:size

[play]
canvas.expect(by_role(Role::List).named("Edit"))?;
canvas.expect(by_text("Duplicate"))?;
canvas.expect_accessible()?;
