[logic]
use telar::Role;
use telar::preview::{by_role, by_text};

[previews "Display/Bubble group" layout:centered]
Consecutive bubbles of one sender, set closer together, each rounding less the corners on its own side where it meets the one before it or after it. A reader hears each bubble as it would alone.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
bubble_group width:320
    bubble variant:soft tone:neutral
        text "Bubble group"
    bubble variant:soft tone:neutral
        text "Three bubbles of one sender"
    bubble variant:soft tone:neutral
        text "read one after another."

[play]
canvas.expect(by_text("Bubble group"))?;
canvas.expect(by_text("read one after another."))?;
canvas.expect_absent(by_role(Role::Group))?;
canvas.expect_accessible()?;
