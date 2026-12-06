[logic]
use telar::preview::by_role;
use telar::{ControlSize, Role};

[previews "Layout/List/Rows" layout:padded props:(ItemProps<&'static str>)]

[preview "Default" values(size:ControlSize::Regular) matrix:themes]
list label:"Actions" size:size width:240 height:220
    item key:"rename" label:"Rename" disabled:false
    item key:"duplicate" label:"Duplicate"
    item key:"delete" label:"Delete"

[play]
canvas.click(by_role(Role::Option).named("Duplicate"))?;
canvas.expect_toggled(by_role(Role::Option).named("Duplicate"), true)?;
