[logic]
use telar::preview::{by_role, by_text};
use telar::{HeadingLevel, Role};

[previews "Built-in tags/text" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
text "Text"

[preview "Sizes and weights" matrix:themes]
col gap:8
    text "Export" font_size:24 font_weight:semibold
    text "Choose what to export and at what size." font_size:14
    text "PNG, 2x" font_size:12 color:$theme.muted
    text "Copied" font_size:12 font_style:italic

[preview "Reading state" signals(layer:"Frame 1")]
col gap:8 width:240
    text "Selected: {$layer}"
    button label:"Select the logo" variant:outline on_press:(move |_| layer.set("Logo"))

[play]
canvas.expect(by_text("Selected: Frame 1"))?;
canvas.click(by_role(Role::Button).named("Select the logo"))?;
canvas.expect(by_text("Selected: Logo"))?;

[preview "Wrapped, clamped and cut short"]
col gap:12 width:240
    text "The frame keeps its proportions while a corner is dragged with Shift held."
    text "The frame keeps its proportions while a corner is dragged with Shift held." max_lines:2 ellipsis
    text "The frame keeps its proportions while a corner is dragged with Shift held." text_wrap:nowrap max_lines:1 ellipsis

[preview "Lines drawn through and under" signals(done:true)]
col gap:12
    checkbox selected:done label:"Rename the layers"
    text "Rename the layers" strikethrough:$done
    text "Export the icons" underline
    text "Expotr the icons" underline decoration_style:wavy decoration_color:$theme.error

[preview "Selected and copied" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:8 width:280 selectable
    text "Version 12" font_weight:semibold
    text "Logo resized, and 3 layers renamed."
    text "Not part of what is copied" selectable:false color:$theme.muted

[preview "A heading"]
text "Version history" role:h2 font_size:20 font_weight:semibold

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Version history"))?;
