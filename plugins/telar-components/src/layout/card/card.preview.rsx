[logic]
use crate::previews::sample::{portrait, sunset};
use telar::preview::{by_role, by_text};
use telar::{
    ControlSize, HeadingLevel, Key, Link, Location, NamedKey, Role, Variant, external,
};

[style]
@thumbnail
    radius: $theme.radius_item

[previews "Layout/Card" layout:centered]
A card sets apart what belongs together, as far as its `variant` says: inside the theme's border by default, on its quiet surface, both, or as a ghost with no frame and no padding, a titled block of the page: a cover across its top, a title with a description, an icon or a picture at their start and an action at their end, a body, and a footer of actions on a quiet band at its bottom, each only when it is handed. So one card is a block with a picture across its top, or a row with a picture at its start. A card with a title is a section named by it, and what it holds is read as it would be without the card. With `to` or `on_press` the whole card is pressed, heard as one link or button named by its title, while the controls it holds stay pressed on their own. For a card that is the frame of a radio, a checkbox or a switch, use a `control_card`.

[preview "Default" args(size:ControlSize::Regular) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
card title:"Card" heading_level:HeadingLevel::Three description:"Every save of this file is kept for 30 days." icon:"lucide:file-text" size:size width:340
    button slot:"action" label:"Restore" variant:outline size:size
    text "Restore an earlier save, or copy it into a new file."
    button label:"Open history" size:size

[play]
canvas.expect(by_role(Role::Section).named("Card"))?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Three)).named("Card"))?;
canvas.expect_text("Every save of this file is kept for 30 days.")?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Restore"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Open history"))?;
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

[preview "An icon" matrix:themes]
col gap:12 width:340
    card title:"Brand assets" description:"12 components and 4 color styles." icon:"lucide:folder"
    card title:"Two fonts are missing" description:"Frames that use them export with a fallback." icon:"lucide:info" tone:warning

[play]
canvas.expect(by_role(Role::Section).named("Brand assets"))?;
canvas.expect(by_role(Role::Section).named("Two fonts are missing"))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "An avatar" matrix:themes]
card title:"Version 12" description:"Saved by Mira Okafor, 2 minutes ago." width:340
    avatar slot:"media" label:"Mira Okafor" src:(portrait(1))
    button slot:"action" label:"Restore" variant:outline size:small

[play]
canvas.expect(by_role(Role::Section).named("Version 12"))?;
canvas.expect(by_role(Role::Drawing).named("Mira Okafor"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Restore"))?;
canvas.expect_accessible()?;

[preview "A thumbnail" matrix:themes]
card title:"Summer fair poster" description:"Edited 2 hours ago." width:340
    image @thumbnail slot:"media" src:(sunset()) alt:"" fit:cover width:56 height:40

[play]
canvas.expect(by_role(Role::Section).named("Summer fair poster"))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "As a link" matrix:themes]
card title:"Summer fair poster" description:"Edited 2 hours ago." to:(Location::root().segment("poster")) width:340
    image @thumbnail slot:"media" src:(sunset()) alt:"" fit:cover width:56 height:40
    text "Two pages, shared with the print team."

[play]
let poster = by_role(Role::Link(Link::default())).named("Summer fair poster");
canvas.expect_described(poster.clone(), "Edited 2 hours ago.")?;
canvas.expect_absent(by_role(Role::Section))?;
canvas.expect_absent(by_role(Role::Heading(HeadingLevel::Three)))?;
canvas.click(by_text("Two pages, shared with the print team."))?;
canvas.expect_followed(Location::root().segment("poster"))?;
canvas.click_outside(poster.clone())?;
canvas.tab()?;
canvas.expect_focused(poster)?;
canvas.expect_accessible()?;

[preview "Leaving the application" matrix:themes]
card title:"Color guidelines" description:"The print team's palette, on their site." icon:"lucide:info" to:(external("https://example.com/colors")) width:340

[play]
let guidelines = by_role(Role::Link(Link::default())).named("Color guidelines (external link)");
canvas.click(guidelines)?;
canvas.expect_followed(external("https://example.com/colors"))?;
canvas.expect_accessible()?;

[preview "As a button with an action" signals(opened:0 pinned:false) tags:[stateful] matrix:themes]
col gap:12 width:340
    card title:"Brand colors" description:"Used by 4 files in this team." icon:"lucide:layers" on_press:(move |_| opened.set(opened.get() + 1))
        button slot:"action" label:"Pin" icon:"lucide:star" variant:ghost tone:ink size:small selected:pinned
        text "Ink, Paper, Accent and Warning."
    text "Opened {$opened} times"

[play]
let colors = by_role(Role::Button).named("Brand colors");
let pin = by_role(Role::Button).named("Pin");
canvas.expect_described(colors.clone(), "Used by 4 files in this team.")?;
canvas.expect_absent(by_role(Role::Section))?;
canvas.click(by_text("Ink, Paper, Accent and Warning."))?;
canvas.expect_text("Opened 1 times")?;
canvas.click(pin.clone())?;
canvas.expect_toggled(pin.clone(), true)?;
canvas.expect_text("Opened 1 times")?;
canvas.click_outside(colors.clone())?;
canvas.tab()?;
canvas.expect_focused(colors.clone())?;
canvas.tab()?;
canvas.expect_focused(pin.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(pin, false)?;
canvas.expect_text("Opened 1 times")?;
canvas.tab_back()?;
canvas.expect_focused(colors.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Opened 2 times")?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_text("Opened 3 times")?;
canvas.expect_accessible()?;

[preview "Disabled and loading" signals(opened:0 syncing:false) tags:[stateful] matrix:themes]
col gap:12 width:340
    card title:"Archived project" description:"Restore it from the trash to open it." icon:"lucide:folder" disabled on_press:(move |_| opened.set(opened.get() + 1))
        text "Archived on 3 May."
    card title:"Brand colors" description:"Used by 4 files in this team." icon:"lucide:layers" loading:$syncing on_press:(move |_| syncing.set(true))
    text "Opened {$opened} times"

[play]
let archived = by_role(Role::Button).named("Archived project");
let colors = by_role(Role::Button).named("Brand colors");
canvas.expect_disabled(archived.clone(), true)?;
canvas.click(by_text("Archived on 3 May."))?;
canvas.expect_text("Opened 0 times")?;
canvas.tab()?;
canvas.expect_focused(colors.clone())?;
canvas.expect_busy(colors.clone(), false)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_busy(colors.clone(), true)?;
canvas.expect_focused(colors.clone())?;
canvas.expect_absent(by_role(Role::ProgressBar))?;
canvas.expect_accessible()?;

[preview "As a menu's trigger" matrix:themes]
menu
    card slot:"trigger" title:"Brand refresh" description:"Team workspace, 14 members." icon:"lucide:layers" width:300
    item label:"Switch workspace"
    item label:"Workspace settings"
    separator
    item label:"Leave workspace"

[play]
let workspace = by_role(Role::Button).named("Brand refresh");
canvas.expect_expanded(workspace.clone(), false)?;
canvas.click(workspace.clone())?;
canvas.expect_expanded(workspace.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).named("Switch workspace"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(workspace.clone(), false)?;
canvas.expect_focused(workspace.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(workspace.clone(), true)?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Switch workspace"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_accessible()?;

[preview "A group" matrix:themes]
col role:list a11y_label:"Recent files" width:360
    card role:listitem variant:ghost title:"Summer fair poster" description:"Edited 2 hours ago." to:(Location::root().segment("poster"))
        image @thumbnail slot:"media" src:(sunset()) alt:"" fit:cover width:56 height:40
    col a11y:hidden
        separator
    card role:listitem variant:ghost title:"Brand colors" description:"Edited yesterday." to:(Location::root().segment("colors"))
        image @thumbnail slot:"media" src:(portrait(2)) alt:"" fit:cover width:56 height:40
    col a11y:hidden
        separator
    card role:listitem variant:ghost title:"Export settings" description:"Edited last week." to:(Location::root().segment("export"))
        image @thumbnail slot:"media" src:(portrait(0)) alt:"" fit:cover width:56 height:40

[play]
canvas.expect(by_role(Role::List).named("Recent files"))?;
for index in 0..3 {
    canvas.expect(by_role(Role::ListItem).nth(index))?;
}
canvas.expect_absent(by_role(Role::ListItem).nth(3))?;
let colors = by_role(Role::Link(Link::default())).named("Brand colors");
canvas.expect_inside(colors.clone(), by_role(Role::ListItem).nth(1))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(colors.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_followed(Location::root().segment("colors"))?;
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
    for (variant, title) in [(Variant::Outline, "Team sharing"), (Variant::Soft, "Guest sharing"), (Variant::Solid, "Link sharing"), (Variant::Ghost, "Print sharing")]
        card title:title description:"Who can open this file." variant:variant
            button slot:"action" label:"Reset" variant:ghost size:small
            checkbox label:"Anyone with the link can view" selected:(signal(true))
            checkbox label:"Members can edit" selected:(signal(false))

[play]
for title in [
    "Team sharing",
    "Guest sharing",
    "Link sharing",
    "Print sharing",
] {
    canvas.expect(by_role(Role::Section).named(title))?;
}
canvas.expect_accessible()?;

[preview "Spaced and titled its own way" matrix:themes]
col gap:24 width:360
    card title:"Storage" title_scale:2.0 pad:28 gap:20 description:"42 GB of 100 GB in use."
        checkbox label:"Keep every version" selected:(signal(true))
        checkbox label:"Empty the trash each month" selected:(signal(false))
    card title:"Backups" title_scale:1.0 pad:8 gap:4 description:"The last one ran on Monday."
        checkbox label:"Back up over Wi-Fi alone" selected:(signal(true))
        checkbox label:"Keep one of each month" selected:(signal(false))

[play]
canvas.expect(by_role(Role::Section).named("Storage"))?;
canvas.expect(by_role(Role::Section).named("Backups"))?;
canvas.expect_accessible()?;

[preview "Untitled" matrix:themes]
card width:320
    text "Version history keeps every save for 30 days."
    button label:"Open history"

[play]
canvas.expect_absent(by_role(Role::Section))?;
canvas.click(by_role(Role::Button).named("Open history"))?;
canvas.expect_accessible()?;
