[logic]
use crate::{SidebarContext, SidebarFold};
use telar::preview::{Query, by_role};
use telar::{ControlSize, Key, Link, NamedKey, Role, page_anchor};

fn link(name: &str) -> Query {
    by_role(Role::Link(Link::default())).named(name)
}

[previews "Layout/Sidebar item" layout:fullscreen]
One way through a sidebar: an icon and its words, a link or a button. It marks the page shown, holds a count and an action at its end, opens the level under it, and is its icon alone, named in a tooltip, once the sidebar is folded to icons.

[preview "Default" viewport:640x240 matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
sidebar label:"Files" rail:false
    sidebar_item label:"Sidebar item" icon:"lucide:file-text" to:(page_anchor("item"))

[play]
let item = link("Sidebar item");
canvas.tab()?;
canvas.expect_focused(item.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_followed(page_anchor("item"))?;
canvas.expect_accessible()?;

[preview "Icons, the current page, counts and actions" viewport:640x320 matrix:(mode dir)]
sidebar label:"Files" rail:false
    sidebar_group label:"Files"
        sidebar_item label:"Drafts" icon:"lucide:file-text" to:(page_anchor("drafts")) current
            tag slot:"trailing" label:"3" a11y_label:"3 unread" size:ControlSize::Small
        sidebar_item label:"Harbor, the whole identity and its guide" icon:"lucide:folder" to:(page_anchor("harbor"))
            tag slot:"trailing" label:"12" a11y_label:"12 comments" size:ControlSize::Small
            button slot:"action" icon:"lucide:star" label:"Star Harbor" variant:ghost tone:ink size:ControlSize::Small on_press:(move |_| actions.log("star", Vec::new()))
        sidebar_item label:"Archive" icon:"lucide:trash" disabled on_press:(|_| {})
        sidebar_item label:"Help" icon:"lucide:info" to:(telar::external("https://example.com/help"))

[play]
let drafts = link("Drafts");
let harbor = link("Harbor, the whole identity and its guide");
let star = by_role(Role::Button).named("Star Harbor");
canvas.expect_current(drafts.clone(), true)?;
canvas.expect(by_role(Role::Label).named("3 unread"))?;
canvas.expect_disabled(by_role(Role::Button).named("Archive"), true)?;
canvas.tab()?;
canvas.expect_focused(drafts.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(harbor.clone())?;
canvas.tab()?;
canvas.expect_focused(star.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("star", 1)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.hover(harbor)?;
canvas.click(star)?;
canvas.expect_action("star", 2)?;
canvas.expect_accessible()?;

[preview "A level under it" viewport:640x360 tags:[stateful] matrix:(mode dir)]
sidebar label:"Files" rail:false
    sidebar_item label:"Components" icon:"lucide:folder" on_change:(|_| {})
        tag slot:"trailing" label:"3" a11y_label:"3 components" size:ControlSize::Small
        sidebar_item label:"Buttons" to:(page_anchor("buttons"))
        sidebar_item label:"Fields"
            sidebar_item label:"Text field" to:(page_anchor("text-field"))
    sidebar_item label:"Projects" icon:"lucide:folder" to:(page_anchor("projects")) open:(signal(true))
        sidebar_item label:"Harbor" to:(page_anchor("harbor")) current

[play]
let components = by_role(Role::Button).named("Components");
let fields = by_role(Role::Button).named("Fields");
let projects = link("Projects");
let under_projects = by_role(Role::Button).named("Projects");
let (into, out) = canvas.line_arrows();
canvas.expect_expanded(components.clone(), false)?;
canvas.expect_no_text("Buttons")?;
canvas.click(components.clone())?;
canvas.expect_expanded(components.clone(), true)?;
canvas.expect_action("on_change", 1)?;
canvas.expect(link("Buttons"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(fields.clone())?;
canvas.press(Key::Named(into.clone()))?;
canvas.expect_expanded(fields.clone(), true)?;
canvas.expect_text("Text field")?;
canvas.press(Key::Named(out))?;
canvas.expect_expanded(fields, false)?;
canvas.expect_expanded(under_projects.clone(), true)?;
canvas.click(under_projects)?;
canvas.expect_no_text("Harbor")?;
canvas.click(projects.clone())?;
canvas.expect_followed(page_anchor("projects"))?;
canvas.expect_no_text("Harbor")?;
canvas.press(Key::Named(into))?;
canvas.expect_text("Harbor")?;
canvas.expect_accessible()?;

[preview "Still coming" viewport:640x240 matrix:themes]
sidebar label:"Files" rail:false
    sidebar_group label:"Projects"
        box role:status a11y_label:"Loading projects"
            col gap:8 a11y:hidden
                for _ in 0..4
                    box axis:col justify:center height:32 pad_x:8
                        skeleton lines:1

[play]
canvas.expect(by_role(Role::Status).named("Loading projects"))?;

[preview "A switcher in the header" viewport:640x320 tags:[stateful] matrix:themes]
sidebar label:"Files" rail:false
    menu slot:"header"
        sidebar_item slot:"trigger" label:"Harbor Studio" icon:"lucide:grid-3x3"
        item label:"Harbor Studio" on_press:(move |_| actions.log("choose", vec!["Harbor Studio".to_string()]))
        item label:"Atlas Press" on_press:(move |_| actions.log("choose", vec!["Atlas Press".to_string()]))
    sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {})

[play]
let switcher = by_role(Role::Button).named("Harbor Studio");
canvas.expect_expanded(switcher.clone(), false)?;
canvas.click(switcher.clone())?;
canvas.expect_expanded(switcher.clone(), true)?;
canvas.click(by_role(Role::MenuItem).named("Atlas Press"))?;
canvas.expect_action("choose", 1)?;
canvas.expect_expanded(switcher.clone(), false)?;
canvas.expect_focused(switcher)?;
canvas.expect_accessible()?;

[preview "Folded to icons" signals(open:false) viewport:640x320 tags:[stateful] matrix:(mode dir)]
sidebar label:"Files" fold:SidebarFold::Icon open:open rail:false
    sidebar_group label:"Files"
        button slot:"action" icon:"lucide:plus" label:"Add a file" variant:ghost tone:ink size:ControlSize::Small on_press:(|_| {})
        sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {}) current
            tag slot:"trailing" label:"3" a11y_label:"3 unread" size:ControlSize::Small
        sidebar_item label:"Projects" icon:"lucide:folder"
            sidebar_item label:"Harbor" on_press:(|_| {})
        sidebar_item label:"Vellum" on_press:(|_| {})

[play]
let drafts = by_role(Role::Button).named("Drafts");
let projects = by_role(Role::Button).named("Projects");
canvas.expect_no_text("Files")?;
canvas.expect_absent(by_role(Role::Button).named("Add a file"))?;
canvas.expect_absent(by_role(Role::Label).named("3 unread"))?;
canvas.expect_text("V")?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.expect_focused(drafts)?;
canvas.expect_text("Drafts")?;
canvas.click(projects.clone())?;
canvas.expect_expanded(projects, true)?;
canvas.expect_text("Harbor")?;
canvas.expect_text("Files")?;
