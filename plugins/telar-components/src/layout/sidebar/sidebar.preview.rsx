[logic]
use crate::{SidebarArrangement, SidebarContext, SidebarFold, strings};
use telar::preview::{Query, by_role, by_text};
use telar::{Key, Link, NamedKey, Role, Side, page_anchor, stored_preference};

const FILES: [&str; 14] = [
    "Harbor",
    "Atlas",
    "Meridian",
    "Tideline",
    "Fieldnotes",
    "Quarry",
    "Lantern",
    "Orchard",
    "Switchback",
    "Paperweight",
    "Longshore",
    "Halftone",
    "Vellum",
    "Winterline",
];

fn link(name: &str) -> Query {
    by_role(Role::Link(Link::default())).named(name)
}

fn shown_words(open: bool) -> &'static str {
    match open {
        true => "Files are shown",
        false => "Files are hidden",
    }
}

fn swatches(sidebar: SidebarContext) -> &'static str {
    match sidebar.shows_icons() {
        true => "8",
        false => "Eight swatches of the harbor palette",
    }
}

[previews "Layout/Sidebar" layout:fullscreen]
A panel beside the page for the way around an application: a header and a footer that stay put, and between them content that scrolls. Folded it slides away or narrows to its items' icons, by its rail, its chord or the trigger; on a narrow surface it opens in a drawer over the page instead, and shuts as a link in it is followed.

[preview "Default" signals(open:true) args(files:SidebarContext::new()) viewport:760x420 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
sidebar label:"Sidebar" open:open context:files
    text "Sidebar" slot:"header" font_weight:semibold
    sidebar_group label:"Files"
        sidebar_item label:"Drafts" icon:"lucide:file-text" current to:(page_anchor("drafts"))
        sidebar_item label:"Projects" icon:"lucide:folder" to:(page_anchor("projects"))
        sidebar_item label:"Fonts" icon:"lucide:layers" to:(page_anchor("fonts"))
    sidebar_item slot:"footer" label:"Settings" icon:"lucide:settings" on_press:(|_| {})
    col slot:"page" pad:16 gap:12
        sidebar_trigger sidebar:files align_self:start
        text "Drafts"

[play]
let trigger =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::TOGGLE_SIDEBAR)));
let panel = by_role(Role::Navigation).named("Sidebar");
let drafts = link("Drafts");
let rail = by_role(Role::Splitter);
canvas.expect(panel.clone())?;
canvas.expect(by_role(Role::Main))?;
canvas.expect_expanded(trigger.clone(), true)?;
canvas.expect_value(rail.clone(), 224.0)?;
canvas.expect_accessible()?;
canvas.click(trigger.clone())?;
canvas.expect_expanded(trigger.clone(), false)?;
canvas.expect_absent(panel.clone())?;
canvas.expect_absent(drafts.clone())?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_expanded(trigger.clone(), true)?;
canvas.expect(drafts.clone())?;
canvas.click(rail.clone())?;
canvas.expect_expanded(trigger.clone(), false)?;
canvas.click(trigger)?;
canvas.drag(rail.clone(), 0.0, 40.0)?;
canvas.expect_value(rail, 224.0)?;
canvas.expect(drafts)?;

[preview "The rail" signals(open:true width:240.0f32) viewport:760x420 tags:[stateful]]
sidebar label:"Files" open:open panel_width:width rail_label:"Resize the files" fold:SidebarFold::Icon
    sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {})
    col slot:"page" pad:16
        text "Artboards"

[play]
let rail = by_role(Role::Splitter).named("Resize the files");
let drafts = by_role(Role::Button).named("Drafts");
let (wider, _) = canvas.line_arrows();
let outward = if canvas.direction().is_rtl() {
    -1.0
} else {
    1.0
};
canvas.expect_value(rail.clone(), 240.0)?;
canvas.drag(rail.clone(), 60.0 * outward, 0.0)?;
canvas.expect_value(rail.clone(), 300.0)?;
canvas.expect_focused(rail.clone())?;
canvas.press(Key::Named(wider))?;
canvas.expect_value(rail.clone(), 316.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(rail.clone(), 168.0)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(rail.clone(), 336.0)?;
canvas.expect_text("Drafts")?;
canvas.drag(rail.clone(), -290.0 * outward, 0.0)?;
canvas.expect_no_text("Drafts")?;
canvas.expect(drafts)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Drafts")?;
canvas.expect_value(rail, 336.0)?;

[preview "Folding to icons" args(files:SidebarContext::new()) viewport:760x420 tags:[stateful] matrix:themes]
sidebar label:"Files" fold:SidebarFold::Icon open:(signal(false)) context:files
    sidebar_item slot:"header" label:"Harbor Studio" on_press:(|_| {})
    sidebar_group label:"Files"
        sidebar_item label:"Drafts" icon:"lucide:file-text" current on_press:(|_| {})
        sidebar_item label:"Projects" icon:"lucide:folder" on_press:(|_| {})
        sidebar_item label:"Fonts" icon:"lucide:layers" on_press:(|_| {})
    sidebar_item slot:"footer" label:"Settings" icon:"lucide:settings" on_press:(|_| {})
    col slot:"page" pad:16 gap:12
        sidebar_trigger sidebar:files align_self:start
        text "Drafts of the week"

[play]
let trigger =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::TOGGLE_SIDEBAR)));
let projects = by_role(Role::Button).named("Projects");
canvas.expect(by_role(Role::Navigation).named("Files"))?;
canvas.expect(projects.clone())?;
canvas.expect_no_text("Projects")?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(projects.clone())?;
canvas.expect_text("Projects")?;
canvas.click(trigger)?;
canvas.expect(by_text("Settings"))?;

[preview "Always open" args(files:SidebarContext::new()) viewport:760x420]
sidebar label:"Files" fold:SidebarFold::None context:files
    sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {})
    col slot:"page" pad:16
        sidebar_trigger sidebar:files
        text "Drafts of the week"

[play]
let trigger =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::TOGGLE_SIDEBAR)));
let rail = by_role(Role::Splitter);
canvas.expect_absent(trigger)?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.click(rail.clone())?;
canvas.expect_text("Drafts")?;
canvas.expect_value(rail, 224.0)?;

[preview "Floating" viewport:760x420 matrix:(mode dir)]
sidebar label:"Files" arrangement:SidebarArrangement::Floating
    sidebar_group label:"Files"
        sidebar_item label:"Drafts" icon:"lucide:file-text" current on_press:(|_| {})
        sidebar_item label:"Projects" icon:"lucide:folder" on_press:(|_| {})
    col slot:"page" pad:16
        text "Drafts of the week"

[preview "Inset" viewport:760x420 matrix:(mode dir)]
sidebar label:"Files" arrangement:SidebarArrangement::Inset
    sidebar_group label:"Files"
        sidebar_item label:"Drafts" icon:"lucide:file-text" current on_press:(|_| {})
        sidebar_item label:"Projects" icon:"lucide:folder" on_press:(|_| {})
    col slot:"page" pad:16
        text "Drafts of the week"

[preview "At the end" args(layers:SidebarContext::new()) viewport:760x420 matrix:(mode dir) tags:[stateful]]
sidebar label:"Properties" side:Side::End landmark:Role::Complementary context:layers
    text "Properties" slot:"header" font_weight:semibold
    text "Opacity 100%"
    text "Blend normal"
    row slot:"page" pad:16 justify:between align:start
        text "Artboards"
        sidebar_trigger sidebar:layers

[play]
let panel = by_role(Role::Complementary).named("Properties");
canvas.expect(panel.clone())?;
canvas.expect_absent(by_role(Role::Splitter))?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_absent(panel)?;
canvas.expect_no_text("Blend normal")?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_text("Blend normal")?;

[preview "Held from outside" signals(open:false) viewport:760x420 tags:[stateful]]
col grow:1
    row pad:8 gap:12 align:center
        switch label:"Show the files" selected:open
        text "{shown_words($open)}"
    sidebar label:"Files" open:open on_change:(|_| {})
        sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {})
        col slot:"page" pad:16
            button label:"Artboards" align_self:start

[play]
let drafts = by_role(Role::Button).named("Drafts");
canvas.expect_absent(drafts.clone())?;
canvas.click(by_role(Role::Switch).named("Show the files"))?;
canvas.expect(drafts.clone())?;
canvas.expect_action("on_change", 0)?;
canvas.click(by_role(Role::Button).named("Artboards"))?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_absent(drafts)?;
canvas.expect_text("Files are hidden")?;
canvas.expect_action("on_change", 1)?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_text("Files are shown")?;

[preview "On a narrow surface" args(files:SidebarContext::new()) viewport:393x560 tags:[stateful] matrix:(mode dir)]
sidebar label:"Files" context:files
    sidebar_item slot:"header" label:"Harbor Studio" icon:"lucide:grid-3x3" on_press:(|_| {})
    for name in FILES
        sidebar_item label:name icon:"lucide:file-text" to:(page_anchor("file"))
    sidebar_item slot:"footer" label:"Settings" icon:"lucide:settings" on_press:(|_| {})
    col slot:"page" pad:16 gap:12
        sidebar_trigger sidebar:files align_self:start
        text "Drafts of the week"

[play]
let trigger =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::TOGGLE_SIDEBAR)));
let drawer = by_role(Role::Dialog).named("Files");
let atlas = link("Atlas");
canvas.expect_absent(by_role(Role::Navigation))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_expanded(trigger.clone(), false)?;
canvas.click(trigger.clone())?;
canvas.expect(drawer.clone())?;
canvas.expect(by_role(Role::Button).named("Settings"))?;
canvas.expect_accessible()?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_focused(trigger.clone())?;
canvas.click(trigger.clone())?;
canvas.click(atlas)?;
canvas.expect_followed(page_anchor("file"))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_focused(trigger.clone())?;
canvas.click(trigger)?;
canvas.expect(drawer)?;

[preview "Content of its own" signals(open:true) viewport:760x420 tags:[stateful]]
sidebar label:"Swatches" fold:SidebarFold::Icon open:open landmark:Role::Complementary
    if let Some(sidebar) = SidebarContext::find()
        text "{swatches(sidebar)}"
    col slot:"page" pad:16
        text "Artboards"

[play]
canvas.expect_text("Eight swatches of the harbor palette")?;
canvas.press_with(Key::Char('b'), "Ctrl")?;
canvas.expect_no_text("Eight swatches of the harbor palette")?;
canvas.expect_text("8")?;
