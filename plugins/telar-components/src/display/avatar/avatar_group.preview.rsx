[logic]
use crate::previews::sample::portrait;
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Role};

[previews "Display/Avatar group" layout:centered]
Avatars side by side, each lying over the one before it toward the reading direction, named as a group for a reader. A count at its end says how many more there are than it shows.

[preview "Default" values(size:ControlSize::Regular) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
avatar_group label:"Avatar group" size:size
    avatar label:"Mira Okafor" src:(portrait(0)) size:size
    avatar label:"Tomás Rivera" size:size
    avatar label:"Leila Haddad" src:(portrait(2)) size:size

[play]
canvas.expect(by_role(Role::Label).named("Avatar group"))?;
canvas.expect(by_role(Role::Drawing).named("Tomás Rivera"))?;
canvas.expect_text("TR")?;

[preview "A count" matrix:themes]
avatar_group label:"People editing this file" more:3
    avatar label:"Mira Okafor" src:(portrait(0))
    avatar label:"Tomás Rivera"
    avatar label:"Leila Haddad" src:(portrait(2))
    avatar label:"Jun Park"

[play]
canvas.expect(by_role(Role::Label).named("People editing this file"))?;
canvas.expect_text("+3")?;
canvas.expect(by_role(Role::Label).named("3 more"))?;
canvas.expect_absent(by_text("+3"))?;

[preview "An icon for the count" matrix:themes]
avatar_group label:"Authors of this version" more:12 more_icon:"lucide:plus"
    avatar label:"Mira Okafor" src:(portrait(0))
    avatar label:"Jun Park"

[play]
canvas.expect(by_role(Role::Label).named("12 more"))?;
canvas.expect_no_text("+12")?;
