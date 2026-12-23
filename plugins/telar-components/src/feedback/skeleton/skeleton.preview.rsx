[logic]
use crate::SkeletonShape;
use crate::previews::sample::portrait;
use crate::{metrics, shared};
use telar::preview::{by_role, by_text};
use telar::{ControlSize, LoadingMotion, Role, SizeDimension, ThemeTokens};

/// The built-in theme, its loading placeholders moving as `motion` says.
#[derive(Clone, Copy)]
struct Moving(LoadingMotion);

impl ThemeTokens for Moving {
    fn loading_motion(&self) -> LoadingMotion {
        self.0
    }
}

const MOTIONS: [(LoadingMotion, &str); 3] = [
    (LoadingMotion::Pulse, "Pulse"),
    (LoadingMotion::Shimmer, "Shimmer"),
    (LoadingMotion::Still, "Still"),
];

[previews "Feedback/Skeleton" layout:centered]
A placeholder standing where content is still coming, in the shape it will take, drawn by the same loading placeholder an `image` draws while its picture loads: moving as the theme's `loading_motion` says, every one on a surface in step, and held still under less motion. Lines stand at the height of the text in force and a box at a control's, so a skeleton takes the room its content will. No reader hears a skeleton: the region that is loading says so once, in a `status` of its own, and then shows its content.

[preview "Default" matrix:[(mode size) (mode dir)]]
skeleton lines:3 size:regular width:240

[play]
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "A line" matrix:themes]
skeleton lines:1 width:200

[preview "A box" matrix:themes]
skeleton width:240 height:120

[preview "A circle" matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular)) align:center
    skeleton shape:SkeletonShape::Circle size:small
    skeleton shape:SkeletonShape::Circle
    skeleton shape:SkeletonShape::Circle size:large

[preview "Text" matrix:themes]
grid cols:2 gap:(metrics::gap_xl(ControlSize::Regular)) width:560
    col gap:(metrics::gap_sm(ControlSize::Regular))
        text "Version history" font_size:20
        text "Every save of this file is kept for 30 days, so an earlier one can be restored, or copied into a new file of its own."
        text "Edited 2 hours ago" font_size:12
    col gap:(metrics::gap_sm(ControlSize::Regular))
        col font_size:20
            skeleton lines:1 width:60%
        skeleton lines:3
        col font_size:12
            skeleton lines:1 width:40%

[preview "A card" matrix:themes]
card width:280
    skeleton slot:"cover" height:140
    skeleton lines:3

[preview "A form" matrix:themes]
grid cols:2 gap:(metrics::gap_xl(ControlSize::Regular)) width:560
    col gap:(metrics::gap_lg(ControlSize::Regular))
        text_input label:"File name" value:(signal(String::from("Summer fair poster")))
        text_input label:"Shared with" value:(signal(String::from("Print team")))
        row justify:end
            button label:"Save"
    col gap:(metrics::gap_lg(ControlSize::Regular))
        col gap:(metrics::spacing(ControlSize::Regular) * 0.75)
            col font_size:(shared::CAPTION_RATIO)em height:1lh justify:center
                skeleton lines:1 width:30%
            skeleton
        col gap:(metrics::spacing(ControlSize::Regular) * 0.75)
            col font_size:(shared::CAPTION_RATIO)em height:1lh justify:center
                skeleton lines:1 width:40%
            skeleton
        row justify:end
            skeleton width:64

[preview "A table" matrix:themes]
col width:480
    row gap:(metrics::gap_lg(ControlSize::Regular)) pad_y:(metrics::gap_sm(ControlSize::Regular)) color:$theme.muted
        text "Name" grow:3 basis:0
        text "Kind" grow:1 basis:0
        text "Modified" grow:1 basis:0
    separator
    for row in 0..5
        row gap:(metrics::gap_lg(ControlSize::Regular)) pad_y:(metrics::gap_md(ControlSize::Regular)) align:center
            row gap:(metrics::gap_md(ControlSize::Regular)) align:center grow:3 basis:0
                skeleton shape:SkeletonShape::Circle size:small
                skeleton lines:1 width:(SizeDimension::Percent(if row % 2 == 0 { 0.7 } else { 0.5 }))
            skeleton lines:1 grow:1 basis:0
            skeleton lines:1 grow:1 basis:0

[preview "An avatar's place" matrix:themes]
col gap:(metrics::gap_lg(ControlSize::Regular)) width:280
    row gap:(metrics::gap_md(ControlSize::Large)) align:center
        avatar label:"Mira Okafor" src:(portrait(0)) size:large
        col grow:1
            text "Mira Okafor"
            text "Editing Poster" font_size:12 color:$theme.muted
    row gap:(metrics::gap_md(ControlSize::Large)) align:center
        skeleton shape:SkeletonShape::Circle size:large
        col grow:1
            skeleton lines:1 width:50%
            col font_size:12
                skeleton lines:1 width:70%

[play]
canvas.expect(by_role(Role::Drawing).named("Mira Okafor"))?;
canvas.expect_accessible()?;

[preview "The loading region announced" args(loading:true) matrix:themes]
col gap:(metrics::gap_lg(ControlSize::Regular)) width:280
    button label:(if $loading { "Show the profile" } else { "Load again" }) variant:outline
            on_press:(move || loading.update(|on| *on = !*on))
    // Laid over the region, since a live region laid out with no size is read by none.
    box role:status absolute:fill input_transparent a11y_label:(if $loading { "Loading profile" } else { "" })
    if $loading
        row gap:(metrics::gap_md(ControlSize::Large)) align:center
            skeleton shape:SkeletonShape::Circle size:large
            skeleton lines:2
    else
        row gap:(metrics::gap_md(ControlSize::Large)) align:center
            avatar label:"Mira Okafor" src:(portrait(0)) size:large
            col grow:1
                text "Mira Okafor"
                text "Product designer" color:$theme.muted

[play]
canvas.expect(by_role(Role::Status).named("Loading profile"))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_absent(by_text("Mira Okafor"))?;
canvas.click(by_role(Role::Button).named("Show the profile"))?;
canvas.expect_absent(by_role(Role::Status).named("Loading profile"))?;
canvas.expect(by_role(Role::Drawing).named("Mira Okafor"))?;
canvas.expect(by_text("Product designer"))?;
canvas.click(by_role(Role::Button).named("Load again"))?;
canvas.expect(by_role(Role::Status).named("Loading profile"))?;
canvas.expect_absent(by_text("Product designer"))?;
canvas.expect_accessible()?;

[preview "Each animation" matrix:themes]
row gap:(metrics::gap_xl(ControlSize::Regular))
    for (motion, name) in MOTIONS
        col gap:(metrics::gap_sm(ControlSize::Regular)) width:160
            text "{name}" color:$theme.muted
            row theme:(Moving(motion)) gap:(metrics::gap_md(ControlSize::Regular)) align:center
                skeleton shape:SkeletonShape::Circle
                skeleton lines:2

[play]
canvas.expect_text("Pulse")?;
canvas.expect_text("Shimmer")?;
canvas.expect_text("Still")?;
canvas.expect_accessible()?;
