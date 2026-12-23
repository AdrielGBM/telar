[logic]
use std::time::Duration;

use crate::HoverTokens;
use telar::preview::by_role;
use telar::{
    Axis, HeadingLevel, Key, Link, Location, NamedKey, Role, Side, external,
};

fn page(name: &'static str) -> Location {
    Location::root().segment(name)
}

[previews "Navigation/Navigation menu" layout:centered]
A site's bar of sections: an item with somewhere to go is a link, and an item with content opens a panel of it under the bar, as the pointer rests on it, on a press, or on Down. The pointer crossing into the panel keeps it, and moving on to another item hands the panel over at once. Escape, a press elsewhere, the pointer leaving for a moment, or a link followed puts it away. Use a `menu` for actions instead: a reader hears these as links in a region of navigation.

[preview "Default" viewport:640x360 matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
navigation_menu label:"Navigation menu"
    navigation_menu_item label:"Product"
        col gap:4 width:240
            navigation_menu_link label:"Design" to:(page("design"))
            navigation_menu_link label:"Prototype" to:(page("prototype"))
            navigation_menu_link label:"Handoff" to:(page("handoff"))
    navigation_menu_item label:"Resources"
        col gap:4 width:320
            navigation_menu_link label:"Docs" to:(page("docs"))
            navigation_menu_link label:"Community" to:(external("https://example.com/community"))
    navigation_menu_item label:"Pricing" to:(page("pricing"))

[play]
let (forward, _) = canvas.line_arrows();
let product = by_role(Role::Button).named("Product");
let resources = by_role(Role::Button).named("Resources");
canvas.expect(by_role(Role::Navigation).named("Navigation menu"))?;
canvas.expect(by_role(Role::Link(Link::default())).named("Pricing"))?;
canvas.expect_expanded(product.clone(), false)?;
canvas.hover(product.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_expanded(product.clone(), true)?;
canvas.expect(by_role(Role::Group).named("Product"))?;
canvas.hover(resources.clone())?;
canvas.expect_expanded(resources.clone(), true)?;
canvas.expect_expanded(product.clone(), false)?;
canvas.expect(by_role(Role::Group).named("Resources"))?;
canvas.let_go();
canvas.advance(canvas.within(HoverTokens::current).leave_delay() / 2)?;
canvas.expect(by_role(Role::Group).named("Resources"))?;
canvas.advance(canvas.within(HoverTokens::current).leave_delay())?;
canvas.expect_absent(by_role(Role::Group).named("Resources"))?;
canvas.hover(product.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.click(product.clone())?;
canvas.expect_expanded(product.clone(), true)?;
canvas.let_go();
canvas.advance(Duration::from_secs(1))?;
canvas.expect_expanded(product.clone(), true)?;
canvas.click(product.clone())?;
canvas.expect_expanded(product.clone(), false)?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_expanded(product.clone(), false)?;
canvas.expect_focused(product.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(product.clone(), true)?;
canvas.expect_focused(by_role(Role::Link(Link::default())).named("Design"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::Group).named("Product"))?;
canvas.expect_focused(product.clone())?;
canvas.press(Key::Named(forward))?;
canvas.expect_focused(resources.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(resources.clone(), true)?;
canvas.expect_focused(resources.clone())?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Link(Link::default())).named("Docs"))?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Link(Link::default())).named("Docs"))?;
canvas.expect_followed(page("docs"))?;
canvas.expect_absent(by_role(Role::Group).named("Resources"))?;
canvas.expect_expanded(resources, false)?;
canvas.hover(product.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_expanded(product, true)?;

[preview "Described links and a featured card" viewport:760x420 matrix:themes]
navigation_menu label:"Main"
    navigation_menu_item label:"Product" open:(signal(true))
        row gap:16 align:stretch
            col gap:4 width:280
                navigation_menu_link label:"Design" description:"Lay out screens with auto layout and variables." to:(page("design"))
                navigation_menu_link label:"Prototype" description:"Link frames and play the flow." to:(page("prototype"))
                navigation_menu_link label:"Handoff" description:"Inspect a selection and copy it as CSS." to:(page("handoff"))
            card title:"What's new" heading_level:HeadingLevel::Three description:"Variables now hold colors, numbers and words." width:220
                button slot:"footer" label:"Read the release notes" variant:outline to:(page("releases"))
    navigation_menu_item label:"Resources"
        col gap:4 width:240
            navigation_menu_link label:"Docs" to:(page("docs"))
    navigation_menu_item label:"Pricing" to:(page("pricing"))

[play]
let design = by_role(Role::Link(Link::default())).named("Design");
canvas.expect_expanded(by_role(Role::Button).named("Product"), true)?;
canvas.expect_inside(design.clone(), by_role(Role::Group).named("Product"))?;
canvas.expect_described(
    design.clone(),
    "Lay out screens with auto layout and variables.",
)?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Three)).named("What's new"))?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Link(Link::default())).named("Read the release notes"))?;
canvas.expect_followed(page("releases"))?;
canvas.expect_absent(by_role(Role::Group).named("Product"))?;
canvas.expect_expanded(by_role(Role::Button).named("Product"), false)?;
canvas.click(by_role(Role::Button).named("Product"))?;
canvas.expect(by_role(Role::Section).named("What's new"))?;

[preview "Links only" matrix:themes]
navigation_menu label:"Editor"
    navigation_menu_item label:"Design" to:(page("design")) current
    navigation_menu_item label:"Prototype" to:(page("prototype"))
    navigation_menu_item label:"Help center" to:(external("https://example.com/help"))

[play]
let design = by_role(Role::Link(Link::default())).named("Design");
canvas.expect_current(design.clone(), true)?;
canvas.expect_current(
    by_role(Role::Link(Link::default())).named("Prototype"),
    false,
)?;
canvas.tab()?;
canvas.expect_focused(design)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_focused(
    by_role(Role::Link(Link::default())).named("Help center (external link)"),
)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_followed(external("https://example.com/help"))?;
canvas.expect_accessible()?;

[preview "Held open from outside" values(resources:signal(true)) viewport:640x360 tags:[stateful] matrix:themes]
navigation_menu label:"Main"
    navigation_menu_item label:"Product"
        col gap:4 width:240
            navigation_menu_link label:"Design" to:(page("design"))
    navigation_menu_item label:"Resources" open:resources
        col gap:4 width:240
            navigation_menu_link label:"Docs" description:"Guides and the API reference." to:(page("docs"))
            navigation_menu_link label:"Community" description:"Questions, answers and plugins." to:(page("community"))

[play]
let resources = by_role(Role::Button).named("Resources");
canvas.expect_expanded(resources.clone(), true)?;
canvas.expect(by_role(Role::Group).named("Resources"))?;
canvas.expect_accessible()?;
canvas.click_outside(by_role(Role::Group).named("Resources"))?;
canvas.expect_absent(by_role(Role::Group).named("Resources"))?;
canvas.expect_expanded(resources.clone(), false)?;
canvas.click(resources.clone())?;
canvas.expect_expanded(resources.clone(), true)?;
canvas.click(by_role(Role::Button).named("Product"))?;
canvas.expect_expanded(by_role(Role::Button).named("Product"), true)?;
canvas.expect_expanded(resources, false)?;

[preview "Vertical" viewport:640x360 matrix:themes]
navigation_menu label:"Settings" orientation:Axis::Vertical
    navigation_menu_item label:"Account"
        col gap:4 width:200
            navigation_menu_link label:"Profile" to:(page("profile"))
            navigation_menu_link label:"Security" to:(page("security"))
    navigation_menu_item label:"Team"
        col gap:4 width:200
            navigation_menu_link label:"Members" to:(page("members"))
    navigation_menu_item label:"Billing" to:(page("billing"))

[play]
let account = by_role(Role::Button).named("Account");
let (forward, _) = canvas.line_arrows();
canvas.tab()?;
canvas.expect_focused(account.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(by_role(Role::Button).named("Team"))?;
canvas.expect_expanded(by_role(Role::Button).named("Team"), false)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_focused(account.clone())?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_expanded(account.clone(), true)?;
canvas.expect_focused(by_role(Role::Link(Link::default())).named("Profile"))?;
canvas.expect_accessible()?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(account.clone())?;
canvas.expect_expanded(account, false)?;
canvas.press(Key::Named(forward))?;
canvas.expect_focused(by_role(Role::Link(Link::default())).named("Profile"))?;

[preview "Submenu" viewport:760x420 matrix:themes]
navigation_menu label:"Main"
    navigation_menu_item label:"Product" open:(signal(true))
        navigation_menu label:"Product areas" orientation:Axis::Vertical
            navigation_menu_item label:"Design"
                col gap:4 width:240
                    navigation_menu_link label:"Auto layout" description:"Frames that grow with what they hold." to:(page("auto-layout"))
                    navigation_menu_link label:"Variables" description:"Colors, numbers and words in one place." to:(page("variables"))
            navigation_menu_item label:"Prototype"
                col gap:4 width:240
                    navigation_menu_link label:"Flows" to:(page("flows"))
            navigation_menu_item label:"Handoff" to:(page("handoff"))
    navigation_menu_item label:"Pricing" to:(page("pricing"))

[play]
let design = by_role(Role::Button).named("Design");
canvas.expect(by_role(Role::Navigation).named("Product areas"))?;
canvas.hover(design.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_expanded(design.clone(), true)?;
canvas.expect_expanded(by_role(Role::Button).named("Product"), true)?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Link(Link::default())).named("Variables"))?;
canvas.expect_followed(page("variables"))?;
canvas.expect_absent(by_role(Role::Group).named("Design"))?;
canvas.expect_absent(by_role(Role::Group).named("Product"))?;
canvas.hover(by_role(Role::Button).named("Product"))?;
canvas.advance(Duration::from_secs(1))?;
canvas.hover(design.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_expanded(design, true)?;

[preview "Right to left" viewport:640x360 dir:rtl]
navigation_menu label:"Main"
    navigation_menu_item label:"Product" open:(signal(true))
        col gap:4 width:240
            navigation_menu_link label:"Design" description:"Lay out screens with auto layout and variables." to:(page("design"))
            navigation_menu_link label:"Prototype" description:"Link frames and play the flow." to:(page("prototype"))
    navigation_menu_item label:"Resources"
        col gap:4 width:240
            navigation_menu_link label:"Docs" to:(page("docs"))
    navigation_menu_item label:"Pricing" to:(page("pricing"))

[play]
let resources = by_role(Role::Button).named("Resources");
canvas.expect(by_role(Role::Group).named("Product"))?;
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_focused(resources.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(resources, true)?;
canvas.expect_expanded(by_role(Role::Button).named("Product"), false)?;
canvas.expect_accessible()?;

[preview "In a drawer on a narrow window" values(menu:signal(false)) viewport:360x640 tags:[stateful]]
if use_surface_width() < use_theme_tokens().breakpoint_narrow()
    drawer control:menu title:"Menu" side:Side::Start
        button slot:"trigger" label:"Menu" icon:"lucide:menu" variant:ghost
        col role:navigation a11y_label:"Main" gap:8
            accordion
                accordion_item title:"Product"
                    navigation_menu_link label:"Design" to:(page("design"))
                    navigation_menu_link label:"Prototype" to:(page("prototype"))
                accordion_item title:"Resources"
                    navigation_menu_link label:"Docs" to:(page("docs"))
            link label:"Pricing" to:(page("pricing"))
else
    navigation_menu label:"Main"
        navigation_menu_item label:"Product"
            col gap:4 width:240
                navigation_menu_link label:"Design" to:(page("design"))
                navigation_menu_link label:"Prototype" to:(page("prototype"))
        navigation_menu_item label:"Resources"
            col gap:4 width:240
                navigation_menu_link label:"Docs" to:(page("docs"))
        navigation_menu_item label:"Pricing" to:(page("pricing"))

[play]
canvas.click(by_role(Role::Button).named("Menu"))?;
canvas.expect(by_role(Role::Navigation).named("Main"))?;
canvas.click(by_role(Role::Disclosure).named("Product"))?;
canvas.expect(by_role(Role::Link(Link::default())).named("Design"))?;
canvas.expect_accessible()?;
