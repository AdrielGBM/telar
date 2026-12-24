[logic]
use crate::shared::{IconContentProps, icon_content};
use telar::preview::{by_role, by_text};
use telar::{HeadingLevel, Key, NamedKey, Role};

[previews "Layout/Accordion" layout:centered]
A stack of items, each a title that opens what it holds beneath it, with a rule between one and the next. One item is open at a time unless the accordion is `multiple`. Every header is a stop in the tab order, and Up and Down move between headers too. A reader meets each title as a heading holding the disclosure that opens its item.

[preview "Default" tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
accordion heading_level:HeadingLevel::Three multiple:false size:regular width:320
    accordion_item title:"Fill" open:(signal(true))
        text "Solid, #2F6FEB at 100%."
    accordion_item title:"Stroke"
        text "Inside, 1 px, #1A1A1A."
    accordion_item title:"Effects"
        text "A drop shadow, 4 px down, blurred 12 px."

[play]
let fill = by_role(Role::Disclosure).named("Fill");
let stroke = by_role(Role::Disclosure).named("Stroke");
canvas.expect(by_role(Role::Heading(HeadingLevel::Three)).named("Fill"))?;
canvas.expect_expanded(fill.clone(), true)?;
canvas.expect_text("Solid, #2F6FEB at 100%.")?;
canvas.click(stroke.clone())?;
canvas.expect_expanded(stroke.clone(), true)?;
canvas.expect_expanded(fill.clone(), false)?;
canvas.expect_text("Inside, 1 px, #1A1A1A.")?;
canvas.expect_absent(by_text("Solid, #2F6FEB at 100%."))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(by_role(Role::Disclosure).named("Effects"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(fill.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_focused(by_role(Role::Disclosure).named("Effects"))?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(fill.clone(), true)?;
canvas.expect_expanded(stroke.clone(), false)?;
canvas.tab()?;
canvas.expect_focused(stroke.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(stroke, true)?;
canvas.click(by_role(Role::Disclosure).named("Effects"))?;
canvas.click(by_role(Role::Disclosure).named("Effects"))?;
canvas.expect_expanded(by_role(Role::Disclosure).named("Effects"), false)?;
canvas.expect_accessible()?;

[preview "Several open" matrix:themes]
accordion multiple width:320
    accordion_item title:"Fill" open:(signal(true))
        text "Solid, #2F6FEB at 100%."
    accordion_item title:"Stroke" open:(signal(true))
        text "Inside, 1 px, #1A1A1A."
    accordion_item title:"Effects"
        text "A drop shadow, 4 px down, blurred 12 px."

[play]
let effects = by_role(Role::Disclosure).named("Effects");
canvas.click(effects.clone())?;
canvas.expect_expanded(effects, true)?;
canvas.expect_expanded(by_role(Role::Disclosure).named("Fill"), true)?;
canvas.expect_expanded(by_role(Role::Disclosure).named("Stroke"), true)?;
canvas.expect_accessible()?;

[preview "A disabled item" matrix:themes]
accordion width:320
    accordion_item title:"Fill"
        text "Solid, #2F6FEB at 100%."
    accordion_item title:"Prototype links" disabled
        text "Links to other frames, on click."
    accordion_item title:"Export"
        text "PNG at 2x."

[play]
let links = by_role(Role::Disclosure).named("Prototype links");
canvas.expect_disabled(links.clone(), true)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Disclosure).named("Fill"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Disclosure).named("Export"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_focused(by_role(Role::Disclosure).named("Fill"))?;
canvas.expect_expanded(links, false)?;
canvas.expect_accessible()?;

[preview "Icons and descriptions" matrix:themes]
accordion width:320
    accordion_item title:"Layers" description:"12 layers in 3 groups" open:(signal(true))
        icon_content slot:"leading" icon:"lucide:layers"
        text "Frame 1, Logo, Header and 9 more."
    accordion_item title:"Assets" description:"Colors, text styles and components"
        icon_content slot:"leading" icon:"lucide:star"
        text "4 colors, 6 text styles, 18 components."
    accordion_item title:"Version history" description:"Kept for 30 days"
        icon_content slot:"leading" icon:"lucide:file-text"
        text "Last saved 5 minutes ago."

[play]
canvas.expect_described(
    by_role(Role::Disclosure).named("Assets"),
    "Colors, text styles and components",
)?;
canvas.expect_accessible()?;

[preview "In a card" matrix:themes]
card title:"Preferences" description:"How this file behaves for everyone on the team." width:360
    accordion heading_level:HeadingLevel::Four
        accordion_item title:"Snapping"
            text "Snap to the pixel grid and to other layers."
        accordion_item title:"Nudge amount"
            text "1 px, or 10 px with Shift."
        accordion_item title:"Units"
            text "Pixels, shown with no decimals."

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::Four)).named("Units"))?;
canvas.click(by_role(Role::Disclosure).named("Units"))?;
canvas.expect_text("Pixels, shown with no decimals.")?;
canvas.expect_accessible()?;
