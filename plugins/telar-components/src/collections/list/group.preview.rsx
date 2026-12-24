[logic]
use telar::Role;
use telar::preview::by_role;

[previews "Collections/List/Rows" layout:padded props:(GroupProps<&'static str>)]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
list label:"Actions" width:240 height:220
    group label:"Edit"
        item key:"undo" label:"Undo"
        item key:"redo" label:"Redo"
    separator
    group label:"View"
        item key:"zoom-in" label:"Zoom in"
        item key:"zoom-out" label:"Zoom out"

[play]
let group = |name| by_role(Role::NamedGroup).named(name);
canvas.expect_inside(by_role(Role::Option).named("Redo"), group("Edit"))?;
canvas.expect_inside(by_role(Role::Option).named("Zoom in"), group("View"))?;
canvas.expect_described(by_role(Role::Option).named("Zoom in"), None)?;
canvas.expect_accessible()?;
