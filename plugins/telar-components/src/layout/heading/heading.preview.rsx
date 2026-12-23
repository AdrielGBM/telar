[logic]
use crate::metrics;
use telar::preview::by_role;
use telar::{ControlSize, HeadingLevel, Role};

[previews "Layout/Heading" layout:centered]

[preview "Default" matrix:(mode dir)]
heading text:"Heading" level:HeadingLevel::Two

[preview "Levels"]
col gap:(metrics::gap_md(ControlSize::Regular))
    for level in HeadingLevel::ALL
        heading text:"Heading {level.get()}" level:level

[play]
for level in HeadingLevel::ALL {
    canvas.expect(by_role(Role::Heading(level)).named(format!("Heading {}", level.get())))?;
}
