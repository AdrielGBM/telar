[logic]
use crate::HoverTokens;
use crate::previews::sample::{Sample, sample_commands};
use crate::shared::{IconContentProps, icon_content};
use telar::preview::by_role;
use telar::{CommandScope, Key, NamedKey, Role, commands};

/// What the File menu's rows run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FileCommand {
    New,
    Open,
    Save,
    Export,
}

const UNITS: [&str; 3] = ["Pixels", "Points", "Inches"];

[previews "Overlays/Menubar" layout:padded]
A bar of menus, each one's trigger a button: one stop in the tab order whose arrows walk the menus, Down, Enter or Space opening the one under the cursor. With a menu open, Left and Right move to the menu beside it and the pointer reaching another item opens that one at once. F10 brings the keyboard to the bar. Use a `toolbar` for controls that act at once, and a `navigation_menu` for links.

[preview "Default" viewport:720x320 matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row commands:(sample_commands())
    menubar label:"Menubar"
        menu on_activate:(|_: FileCommand| {})
            button slot:"trigger" label:"File" variant:ghost tone:ink
            item key:FileCommand::New command:Sample::NewFile
            item key:FileCommand::Open command:Sample::Open
            item key:FileCommand::Save command:Sample::Save
            separator
            item key:FileCommand::Export command:Sample::Export
        menu
            button slot:"trigger" label:"Edit" variant:ghost tone:ink
            item command:Sample::Undo
            item command:Sample::Redo disabled
            separator
            item command:Sample::Duplicate
            item command:Sample::Group
        menu
            button slot:"trigger" label:"View" variant:ghost tone:ink
            item command:Sample::ZoomIn
            item command:Sample::ZoomOut

[play]
let (forward, back) = canvas.line_arrows();
let bar = by_role(Role::MenuBar).named("Menubar");
let file = by_role(Role::MenuItem).named("File");
let edit = by_role(Role::MenuItem).named("Edit");
let view = by_role(Role::MenuItem).named("View");
canvas.expect(bar.clone())?;
canvas.expect_expanded(file.clone(), false)?;
canvas.expect_absent(by_role(Role::Button))?;
canvas.tab()?;
canvas.expect_focused(bar.clone())?;
canvas.expect_cursor(file.clone())?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_cursor(edit.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(view.clone())?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_cursor(file.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(file.clone(), true)?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("New file"))?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_expanded(file.clone(), false)?;
canvas.expect_expanded(edit.clone(), true)?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Undo"))?;
canvas.press(Key::Named(back.clone()))?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_expanded(view.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::Menu))?;
canvas.expect_focused(bar.clone())?;
canvas.expect_cursor(view.clone())?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(file.clone(), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(by_role(Role::Menu))?;
canvas.expect_focused(bar.clone())?;
canvas.click(edit.clone())?;
canvas.expect_expanded(edit.clone(), true)?;
canvas.hover(view.clone())?;
canvas.expect_expanded(view.clone(), true)?;
canvas.expect_expanded(edit.clone(), false)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(bar.clone())?;
canvas.expect_cursor(view.clone())?;
canvas.hover(file.clone())?;
canvas.advance(canvas.within(HoverTokens::current).open_delay())?;
canvas.expect_expanded(file.clone(), false)?;
canvas.press(Key::Named(NamedKey::F10))?;
canvas.expect_cursor(file.clone())?;
canvas.click(file.clone())?;
canvas.expect_expanded(file, true)?;
canvas.expect_accessible()?;

[preview "Ticks" signals(rulers:true snap:false grid:true) viewport:720x320 tags:[stateful] matrix:themes]
row commands:(commands(CommandScope::Within, move |command: Sample| {
    if command == Sample::Rulers {
        rulers.update(|on| *on = !*on);
    }
}))
    menubar label:"Editor"
        menu
            button slot:"trigger" label:"File" variant:ghost tone:ink
            item command:Sample::NewFile
        menu
            button slot:"trigger" label:"View" variant:ghost tone:ink
            item command:Sample::Rulers selected:rulers
            item label:"Snap to pixel grid" selected:snap
            item label:"Layout grid" selected:grid

[play]
let view = by_role(Role::MenuItem).named("View");
let snap = by_role(Role::MenuItemCheckBox).containing("Snap to pixel grid");
canvas.click(view.clone())?;
canvas.expect_toggled(by_role(Role::MenuItemCheckBox).containing("Rulers"), true)?;
canvas.expect_toggled(snap.clone(), false)?;
canvas.click(snap.clone())?;
canvas.expect_absent(by_role(Role::Menu))?;
canvas.click(view)?;
canvas.expect_toggled(snap, true)?;
canvas.expect_accessible()?;

[preview "Radios" signals(unit:0usize) viewport:720x320 tags:[stateful] matrix:themes]
row commands:(sample_commands())
    menubar label:"Editor"
        menu
            button slot:"trigger" label:"File" variant:ghost tone:ink
            item command:Sample::NewFile
        menu
            button slot:"trigger" label:"Units" variant:ghost tone:ink
            group label:"Ruler units"
                for at in 0..UNITS.len()
                    item label:(UNITS[at]) selected:(unit.is(at)) toggle:ItemToggle::Radio

[play]
let units = by_role(Role::MenuItem).named("Units");
canvas.tab()?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_toggled(by_role(Role::MenuItemRadio).containing("Pixels"), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(by_role(Role::Menu))?;
canvas.click(units)?;
canvas.expect_toggled(by_role(Role::MenuItemRadio).containing("Points"), true)?;
canvas.expect_toggled(by_role(Role::MenuItemRadio).containing("Pixels"), false)?;
canvas.expect_accessible()?;

[preview "A submenu" viewport:720x320 matrix:themes]
row commands:(sample_commands())
    menubar label:"Editor"
        menu
            button slot:"trigger" label:"File" variant:ghost tone:ink
            item command:Sample::NewFile
            submenu label:"Export as"
                item label:"PNG"
                item label:"SVG"
                item label:"PDF"
            item command:Sample::Close
        menu
            button slot:"trigger" label:"Edit" variant:ghost tone:ink
            item command:Sample::Undo

[play]
let (forward, back) = canvas.line_arrows();
let file = by_role(Role::MenuItem).named("File");
let export = by_role(Role::MenuItem).named("Export as");
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(export.clone())?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_expanded(export.clone(), true)?;
canvas.expect_expanded(file.clone(), true)?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_expanded(export.clone(), false)?;
canvas.expect_expanded(file.clone(), true)?;
canvas.press(Key::Named(forward.clone()))?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_expanded(file.clone(), false)?;
canvas.expect_expanded(by_role(Role::MenuItem).named("Edit"), true)?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_expanded(file.clone(), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect(by_role(Role::MenuItem).containing("SVG"))?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_absent(by_role(Role::MenuItem).containing("SVG"))?;
canvas.hover(export.clone())?;
canvas.advance(canvas.within(HoverTokens::current).submenu_delay())?;
canvas.expect_expanded(export.clone(), true)?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_expanded(export.clone(), false)?;
canvas.press(Key::Named(forward.clone()))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("SVG"))?;
canvas.expect_accessible()?;

[preview "Icons" viewport:720x320 matrix:themes]
row commands:(sample_commands())
    menubar label:"Editor"
        menu
            button slot:"trigger" label:"Edit" variant:ghost tone:ink
            item command:Sample::Duplicate
                icon_content slot:"leading" icon:"lucide:copy"
            item command:Sample::Group
                icon_content slot:"leading" icon:"lucide:group"
            separator
            item label:"Delete" tone:danger
                icon_content slot:"leading" icon:"lucide:trash"
        menu
            button slot:"trigger" label:"Arrange" variant:ghost tone:ink
            item label:"Show layers"
                icon_content slot:"leading" icon:"lucide:layers"

[play]
canvas.click(by_role(Role::MenuItem).named("Edit"))?;
canvas.expect(by_role(Role::MenuItem).containing("Duplicate"))?;
canvas.expect_accessible()?;

[preview "Right to left" viewport:720x320 dir:rtl]
row commands:(sample_commands())
    menubar label:"Editor"
        menu
            button slot:"trigger" label:"File" variant:ghost tone:ink
            item command:Sample::NewFile
            item command:Sample::Open
        menu
            button slot:"trigger" label:"Edit" variant:ghost tone:ink
            item command:Sample::Undo
        menu
            button slot:"trigger" label:"View" variant:ghost tone:ink
            item command:Sample::ZoomIn

[play]
let edit = by_role(Role::MenuItem).named("Edit");
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_cursor(edit.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_expanded(by_role(Role::MenuItem).named("View"), true)?;
canvas.press(Key::Named(NamedKey::ArrowRight))?;
canvas.expect_expanded(edit, true)?;
canvas.expect_accessible()?;
