[logic]
use crate::previews::sample::sunset;
use telar::preview::by_role;
use telar::{ControlSize, HeadingLevel, Role, Variant};

[previews "Layout/Card" layout:centered]
A card sets apart what belongs together, as far as its `variant` says: inside the theme's border by default, on its quiet surface, both, or as a ghost with no frame and no padding, a titled block of the page: a cover across its top, a title with a description and an action at its end, a body, and a footer of actions on a quiet band at its bottom, each only when it is handed. It is no control: a card with a title is a section named by it, and what it holds is read as it would be without the card. For a card that is the frame of a radio, a checkbox or a switch, use a `control_card`.

[preview "Default" values(size:ControlSize::Regular) matrix:(mode size)]
card title:"Version history" heading_level:HeadingLevel::Three description:"Every save of this file is kept for 30 days." size:size width:320
    text "Restore an earlier save, or copy it into a new file."
    button label:"Open history" size:size

[play]
canvas.expect(by_role(Role::Section).named("Version history"))?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Three)).named("Version history"))?;
canvas.expect_text("Every save of this file is kept for 30 days.")?;
canvas.click(by_role(Role::Button).named("Open history"))?;
canvas.expect_accessible()?;

[preview "With an action" matrix:themes]
card title:"Brand colors" description:"Used by 4 files in this team." width:320
    button slot:"action" label:"Publish" variant:outline size:small
    text "Ink, Paper, Accent and Warning, with a light and a dark value each."
    button label:"Edit colors" variant:outline

[play]
canvas.expect(by_role(Role::Section).named("Brand colors"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Publish"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Edit colors"))?;
canvas.expect_accessible()?;

[preview "With a footer" matrix:themes]
card title:"Export" description:"Frames are exported at twice their size." width:320
    checkbox label:"Include hidden layers" selected:(signal(false))
    checkbox label:"Keep the background" selected:(signal(true))
    button slot:"footer" label:"Cancel" variant:outline
    button slot:"footer" label:"Export"

[play]
canvas.expect(by_role(Role::Section).named("Export"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::CheckBox).named("Include hidden layers"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::CheckBox).named("Keep the background"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Export"))?;
canvas.expect_accessible()?;

[preview "With a cover" matrix:themes]
card title:"Summer fair poster" description:"Edited 2 hours ago." width:280
    image slot:"cover" src:(sunset()) alt:"A sunset over the sea" fit:cover width:100% height:140
    text "Two pages, shared with the print team."
    button slot:"footer" label:"Open"

[play]
canvas.expect(by_role(Role::Section).named("Summer fair poster"))?;
canvas.expect(by_role(Role::Drawing).named("A sunset over the sea"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Open"))?;
canvas.expect_accessible()?;

[preview "Long body" matrix:themes]
card title:"Release notes" description:"Version 2.4" width:320
    text "Components can now hold slots of their own, so a caller places a button at the end of a header or a picture across the top without wrapping the component in a frame of its own."
    text "Frames remember the padding they were given when they are detached from a component, and pasting a style keeps the effects it carried."
    text "Exports at three times their size no longer blur thin strokes, and a PDF keeps its fonts as text."
    button slot:"footer" label:"Close" variant:outline

[play]
canvas.expect(by_role(Role::Section).named("Release notes"))?;
canvas.expect_text("Exports at three times their size no longer blur thin strokes, and a PDF keeps its fonts as text.")?;
canvas.expect(by_role(Role::Button).named("Close"))?;
canvas.expect_accessible()?;

[preview "Variants" matrix:themes]
grid cols:2 gap:24 width:680
    for variant in [Variant::Outline, Variant::Soft, Variant::Solid, Variant::Ghost]
        card title:"Sharing" description:"Who can open this file." variant:variant
            button slot:"action" label:"Reset" variant:ghost size:small
            checkbox label:"Anyone with the link can view" selected:(signal(true))
            checkbox label:"Members can edit" selected:(signal(false))

[play]
for index in 0..4 {
    canvas.expect(by_role(Role::Section).named("Sharing").nth(index))?;
}
canvas.expect_absent(by_role(Role::Section).named("Sharing").nth(4))?;
canvas.expect_accessible()?;

[preview "Untitled" matrix:themes]
card width:320
    text "Version history keeps every save for 30 days."
    button label:"Open history"

[play]
canvas.expect_absent(by_role(Role::Section))?;
canvas.click(by_role(Role::Button).named("Open history"))?;
canvas.expect_accessible()?;
