[logic]
use crate::previews::sample::{Sample, sample_commands};
use crate::shared::{IconContentProps, icon_content};
use telar::preview::by_role;
use telar::{ControlSize, Key, NamedKey, Role};

/// What the command menus' rows run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Command {
    Duplicate,
    Group,
    Ungroup,
    DarkMode,
    ZoomIn,
    ZoomOut,
    Grid,
    Export,
    Print,
}

[previews "Overlays/Command menu" layout:centered]
A menu searched by typing, in a dialog near the top of the window, opened from the control in its trigger slot or from its control. Its rows are a menu's rows. The keyboard goes into its search field and stays there: typing narrows the rows to the ones that match, the arrows walk them, Enter closes the command menu and runs the row the cursor is on, and Escape or a press on the scrim closes it without running anything, giving the keyboard back to where it was. What was typed is cleared each time it opens.

[preview "Default" args(open:signal(false), size:ControlSize::Regular, grid:signal(false)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row commands:(sample_commands())
    command_menu label:"Command menu" open:open size:size on_activate:(|_| {}) on_open:(|| {}) on_close:(|| {})
        button slot:"trigger" label:"Command menu" size:size
        group label:"Edit"
            item key:Command::Duplicate command:Sample::Duplicate
                icon_content slot:"leading" icon:"lucide:copy"
            item key:Command::Group command:Sample::Group
                icon_content slot:"leading" icon:"lucide:group"
            item key:Command::Ungroup command:Sample::Ungroup
                icon_content slot:"leading" icon:"lucide:ungroup"
        separator
        group label:"View"
            item key:Command::DarkMode label:"Toggle dark mode" keywords:(["theme", "appearance"])
                icon_content slot:"leading" icon:"lucide:moon"
            item key:Command::ZoomIn command:Sample::ZoomIn
                icon_content slot:"leading" icon:"lucide:zoom-in"
            item key:Command::ZoomOut command:Sample::ZoomOut
                icon_content slot:"leading" icon:"lucide:zoom-out"
            item key:Command::Grid label:"Show grid" selected:grid toggle:ItemToggle::Switch
        separator
        group label:"File"
            item key:Command::Export command:Sample::Export
                icon_content slot:"leading" icon:"lucide:download"
            separator
            item key:Command::Print label:"Print…" disabled
                icon_content slot:"leading" icon:"lucide:printer"

[play]
let opener = by_role(Role::Button).named("Command menu");
let menu = by_role(Role::Dialog).named("Command menu");
let field = by_role(Role::TextInput);
let duplicate = by_role(Role::MenuItem).containing("Duplicate");
canvas.expect_absent(menu.clone())?;
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_expanded(opener.clone(), true)?;
canvas.expect_action("on_open", 1)?;
canvas.expect(menu.clone())?;
canvas.expect_focused(field.clone())?;
canvas.expect_accessible()?;
canvas.expect_cursor(duplicate.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Group selection"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_cursor(duplicate.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Export…"))?;
canvas.expect_disabled(by_role(Role::MenuItem).containing("Print…"), true)?;
canvas.expect_focused(field.clone())?;
canvas.type_text(field.clone(), "dup")?;
canvas.expect_cursor(duplicate.clone())?;
canvas.expect_absent(by_role(Role::MenuItem).containing("Zoom in"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(menu.clone())?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_action("on_close", 1)?;
canvas.expect_focused(opener.clone())?;
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_value(field.clone(), "")?;
canvas.expect_action("on_open", 2)?;
canvas.expect(by_role(Role::MenuItem).containing("Zoom in"))?;
canvas.type_text(field.clone(), "theme")?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Toggle dark mode"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(menu.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.expect_focused(opener.clone())?;
canvas.click(opener.clone())?;
canvas.expect_action("on_open", 3)?;
canvas.click_outside(menu.clone())?;
canvas.expect_absent(menu)?;
canvas.expect_focused(opener)?;
canvas.expect_action("on_close", 3)?;
canvas.expect_action("on_activate", 1)?;

[preview "Open" args(open:signal(true), grid:signal(true)) tags:[stateful] matrix:themes]
row commands:(sample_commands())
    command_menu label:"Commands" open:open
        button slot:"trigger" label:"Search commands…"
        group label:"Edit"
            item command:Sample::Duplicate
                icon_content slot:"leading" icon:"lucide:copy"
            item command:Sample::Group
                icon_content slot:"leading" icon:"lucide:group"
        separator
        group label:"View"
            item command:Sample::ZoomIn
                icon_content slot:"leading" icon:"lucide:zoom-in"
            item label:"Show grid" selected:grid toggle:ItemToggle::Switch
        separator
        item command:Sample::Delete tone:danger
            icon_content slot:"leading" icon:"lucide:trash"

[play]
let menu = by_role(Role::Dialog).named("Commands");
let grid = by_role(Role::MenuItemCheckBox).containing("Show grid");
canvas.expect(menu.clone())?;
canvas.expect_focused(by_role(Role::TextInput))?;
canvas.expect_text("Edit")?;
canvas.expect_text("View")?;
canvas.expect_toggled(grid.clone(), true)?;
canvas.expect_accessible()?;
canvas.type_text(by_role(Role::TextInput), "grid")?;
canvas.expect_cursor(grid.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(grid.clone(), false)?;
canvas.expect(menu.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(menu.clone())?;
canvas.click(by_role(Role::Button).named("Search commands…"))?;
canvas.expect(menu)?;
canvas.expect_value(by_role(Role::TextInput), "")?;
canvas.expect_toggled(grid, false)?;

[preview "No results" args(open:signal(true)) tags:[stateful]]
row commands:(sample_commands())
    command_menu label:"Commands" open:open on_activate:(|_| {})
        button slot:"trigger" label:"Search commands…"
        item key:Command::Duplicate command:Sample::Duplicate
        item key:Command::ZoomIn command:Sample::ZoomIn

[play]
let field = by_role(Role::TextInput);
canvas.type_text(field.clone(), "Rotate")?;
canvas.expect_text("No results")?;
canvas.expect(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_absent(by_role(Role::Menu))?;
canvas.expect_focused(field.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect(by_role(Role::Dialog).named("Commands"))?;
canvas.expect_action("on_activate", 0)?;
canvas.expect_accessible()?;
for _ in 0.."Rotate".len() {
    canvas.press(Key::Named(NamedKey::Backspace))?;
}
canvas.expect(by_role(Role::Menu))?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Duplicate"))?;
canvas.type_text(field.clone(), "zoom")?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Zoom in"))?;
canvas.expect_absent(by_role(Role::MenuItem).containing("Duplicate"))?;
for _ in 0.."zoom".len() {
    canvas.press(Key::Named(NamedKey::Backspace))?;
}
canvas.expect(by_role(Role::MenuItem).containing("Duplicate"))?;
canvas.type_text(field.clone(), "Rotate")?;
canvas.expect_text("No results")?;

[preview "Long list" args(open:signal(true)) tags:[stateful] viewport:640x480]
command_menu label:"Commands" open:open
    button slot:"trigger" label:"Go to frame…"
    for n in 1..=40
        item label:(format!("Go to Frame {n}"))

[play]
canvas.expect_cursor(by_role(Role::MenuItem).named("Go to Frame 1"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Go to Frame 40"))?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Go to Frame 1"))?;
canvas.expect_accessible()?;

[preview "Narrow window" args(open:signal(true)) viewport:240x320 tags:[stateful]]
row commands:(sample_commands())
    command_menu label:"Commands" open:open
        button slot:"trigger" label:"Search commands…"
        item command:Sample::Duplicate
            icon_content slot:"leading" icon:"lucide:copy"
        item command:Sample::Group
            icon_content slot:"leading" icon:"lucide:group"
        item command:Sample::Export
            icon_content slot:"leading" icon:"lucide:download"

[play]
canvas.expect(by_role(Role::Dialog).named("Commands"))?;
canvas.expect_focused(by_role(Role::TextInput))?;
canvas.expect_accessible()?;
