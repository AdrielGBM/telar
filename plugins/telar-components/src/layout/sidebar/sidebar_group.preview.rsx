[logic]
use telar::preview::by_role;
use telar::{ControlSize, Key, NamedKey, Role};

[previews "Layout/Sidebar group" layout:fullscreen]
Items of a sidebar under one heading, with an action at its end; a collapsible one is opened and shut by its heading.

[preview "Default" viewport:640x240 matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
sidebar label:"Files" rail:false
    sidebar_group label:"Sidebar group"
        sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {})
        sidebar_item label:"Projects" icon:"lucide:folder" on_press:(|_| {})

[play]
canvas.expect(by_role(Role::NamedGroup).named("Sidebar group"))?;
canvas.expect_text("Sidebar group")?;
canvas.expect_accessible()?;

[preview "Headings and actions" viewport:640x320 matrix:themes]
sidebar label:"Files" rail:false
    sidebar_group label:"Projects"
        button slot:"action" icon:"lucide:plus" label:"Add a project" variant:ghost tone:ink size:ControlSize::Small on_press:(move |_| actions.log("add", Vec::new()))
        sidebar_item label:"Harbor" icon:"lucide:folder" on_press:(|_| {})
        sidebar_item label:"Atlas" icon:"lucide:folder" on_press:(|_| {})
    sidebar_group label:"Account" label_hidden
        sidebar_item label:"Settings" icon:"lucide:settings" on_press:(|_| {})

[play]
canvas.click(by_role(Role::Button).named("Add a project"))?;
canvas.expect_action("add", 1)?;
canvas.expect(by_role(Role::NamedGroup).named("Account"))?;
canvas.expect_no_text("Account")?;
canvas.expect_accessible()?;

[preview "Collapsible" viewport:640x320 tags:[stateful] matrix:(mode dir)]
sidebar label:"Files" rail:false
    sidebar_group label:"Projects" collapsible on_change:(|_| {})
        sidebar_item label:"Harbor" icon:"lucide:folder" on_press:(|_| {})
        sidebar_item label:"Atlas" icon:"lucide:folder" on_press:(|_| {})
    sidebar_group label:"Archive" collapsible open:(signal(false))
        tag slot:"trailing" label:"1" a11y_label:"1 project" size:ControlSize::Small
        sidebar_item label:"Meridian" icon:"lucide:folder" on_press:(|_| {})

[play]
let projects = by_role(Role::Button).named("Projects");
let archive = by_role(Role::Button).named("Archive");
let harbor = by_role(Role::Button).named("Harbor");
canvas.expect_expanded(projects.clone(), true)?;
canvas.expect_expanded(archive.clone(), false)?;
canvas.click(projects.clone())?;
canvas.expect_absent(harbor.clone())?;
canvas.expect_action("on_change", 1)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(archive.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Meridian")?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect(harbor)?;
canvas.expect_accessible()?;
