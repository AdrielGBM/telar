[logic]
use telar::preview::by_role;
use telar::{Link, Role, external};

[previews "Built-in tags/span" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
text
    span "Span"

[preview "Words set apart" matrix:themes]
text max_width:300
    span "Hold "
    span "Shift" font_weight:semibold
    span " to keep the "
    span "proportions" font_style:italic underline
    span " of the "
    span "frame" fill:$theme.highlight_med
    span "."

[preview "A link in a sentence"]
text max_width:300
    span "Read "
    span "how layers are named" to:(external("https://example.com/layers")) underline color:$theme.primary
    span " before exporting."

[play]
canvas.expect(by_role(Role::Link(Link::default())).named("how layers are named"))?;

[preview "A reading above a word"]
text font_size:20
    span "Kerning" ruby:"KUR-ning"
    span " is the room between two letters"

[preview "Boxes in a line of text" signals(exports:0u32) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col width:300 selectable
    text
        span "Press "
        box pad_x:4 radius:3 stroke:$theme.border stroke_width:1
            text "Ctrl E" font_family:monospace font_size:12
        span " or "
        button label:"Export" variant:outline on_press:(move |_| exports.update(|n| *n += 1))
        span " to export the frame, exported {$exports} times so far."

[play]
canvas.click(by_role(Role::Button).named("Export"))?;
canvas.expect_text("exported 1 times")?;
