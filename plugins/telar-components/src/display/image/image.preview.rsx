[logic]
use crate::previews::sample::sunset;
use telar::preview::{by_role, by_text};
use telar::{ImageSource, Role};

[previews "Display/Image" layout:centered]
A picture, named for a reader by its `alt`, or only decorating with `alt:""`. While it loads it is a quiet box of the size it will take; where it cannot be had, that box shows its `alt`.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
image src:(sunset()) alt:"Image" fit:cover width:144 height:96

[play]
canvas.expect(by_role(Role::Drawing).named("Image"))?;

[preview "States" values(width:144.0) matrix:themes]
row gap:16
    image src:(sunset()) alt:"A sunset over the sea" fit:cover width:width height:96
    image src:(ImageSource::Loading) alt:"Loading picture" width:96 height:96
    image src:(ImageSource::Failed) alt:"Chart of sales" width:144 height:96

[play]
canvas.expect(by_role(Role::Drawing).named("A sunset over the sea"))?;
canvas.expect_text("Chart of sales")?;
canvas.expect(by_text("Chart of sales"))?;
