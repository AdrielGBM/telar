[logic]
use crate::features::layout::layers::beside_a_box::{BesideABoxProps, beside_a_box};

[previews "Sandbox/Beside a box" layout:padded]
A panel set beside a box and kept inside an area: above the box where there is room, below it where there is only room there, and at its side where there is neither. It says which side it took.

[preview "Beside a box" snapshot:both matrix:(dir:[ltr rtl])]
beside_a_box

[play]
for (place, side) in [
    ("At the bottom", "Above it"),
    ("At the top", "Below it"),
    ("At the end", "Before it"),
    ("In the middle", "After it"),
] {
    canvas.click(by_role(Role::Button).named(place))?;
    canvas.expect_text(side)?;
}
