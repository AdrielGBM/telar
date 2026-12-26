[logic]
use crate::previews::sample::sunset;
use telar::preview::{by_role, by_text};
use telar::{ImageData, ImageSource, Role};

fn checkers() -> ImageData {
    let square = |at: u32| match (at % 8 + at / 8) % 2 {
        0 => [240, 240, 240, 255],
        _ => [60, 100, 200, 255],
    };
    ImageData::new((0..64).flat_map(square).collect(), 8, 8).expect("the pixels fill the image")
}

[previews "Built-in tags/image" layout:centered]
A picture, named for a reader by its `alt`, or only decorating with `alt:""`. While it loads it is a quiet box of the size it will take; where it cannot be had, that box shows its `alt`.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
image src:(sunset()) alt:"Image" fit:cover width:144 height:96

[play]
canvas.expect(by_role(Role::Drawing).named("Image"))?;

[preview "States" args(width:144.0) matrix:themes]
row gap:16
    image src:(sunset()) alt:"A sunset over the sea" fit:cover width:width height:96
    image src:(ImageSource::Loading) alt:"Loading picture" width:96 height:96
    image src:(ImageSource::Failed) alt:"Chart of sales" width:144 height:96

[play]
canvas.expect(by_role(Role::Drawing).named("A sunset over the sea"))?;
canvas.expect_text("Chart of sales")?;
canvas.expect(by_text("Chart of sales"))?;

[preview "Fitted to its box"]
row gap:16
    col gap:4 align:center
        image src:(sunset()) alt:"A sunset, whole" fit:contain width:96 height:96
        text "contain" font_size:12
    col gap:4 align:center
        image src:(sunset()) alt:"A sunset, cut to its box" fit:cover width:96 height:96
        text "cover" font_size:12
    col gap:4 align:center
        image src:(sunset()) alt:"A sunset, stretched" fit:fill width:96 height:96
        text "fill" font_size:12

[preview "Rounded"]
image src:(sunset()) alt:"A sunset" fit:cover width:96 height:96 radius:full

[preview "Pixels kept hard"]
row gap:16
    image src:(checkers()) alt:"" raster:smooth width:96 height:96
    image src:(checkers()) alt:"" raster:pixel width:96 height:96
