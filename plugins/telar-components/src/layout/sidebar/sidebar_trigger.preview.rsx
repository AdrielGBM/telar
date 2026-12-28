[logic]
use crate::SidebarContext;
use telar::preview::by_role;
use telar::{Role, keys};

[previews "Layout/Sidebar trigger" layout:fullscreen]
The button that opens and folds a sidebar from wherever it stands: in a bar over the page, or in the sidebar's own header.

[preview "Default" args(files:SidebarContext::new()) viewport:640x240 matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
sidebar label:"Files" context:files
    sidebar_item label:"Drafts" icon:"lucide:file-text" on_press:(|_| {})
    row slot:"page" pad:8 gap:8 align_self:start align:center
        sidebar_trigger sidebar:files
        text "Sidebar trigger"

[play]
let panel = by_role(Role::Navigation).named("Files");
canvas.tab()?;
canvas.expect(panel)?;
canvas.expect_accessible()?;

[preview "A name, an icon and keys of the application's" args(layers:SidebarContext::new()) viewport:640x240 tags:[stateful] matrix:themes]
sidebar label:"Layers" context:layers shortcut:(None)
    sidebar_item label:"Frame 1" icon:"lucide:layers" on_press:(|_| {})
    row slot:"page" pad:8
        sidebar_trigger sidebar:layers label:"Layers" icon:"lucide:layers" shortcut:keys!("Alt+L") variant:outline

[play]
let trigger = by_role(Role::Button).named("Layers");
canvas.expect_expanded(trigger.clone(), true)?;
canvas.click(trigger.clone())?;
canvas.expect_expanded(trigger.clone(), false)?;
canvas.expect_absent(by_role(Role::Navigation))?;
canvas.press_with(telar::Key::Char('b'), "Ctrl")?;
canvas.expect_expanded(trigger.clone(), false)?;
canvas.click(trigger)?;
canvas.expect(by_role(Role::Navigation).named("Layers"))?;
