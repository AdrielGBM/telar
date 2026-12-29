[logic]
use crate::previews::sample::{Sample, sample_commands};
use telar::preview::{by_role, by_text};
use telar::{Key, NamedKey, NodeId, Role};

/// What the frame's menu runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Edit {
    Cut,
    Copy,
    Paste,
}

[previews "Overlays/Context menu" layout:padded]
A menu of rows about what its `target` holds, opened where it was asked for: where it was pressed for a secondary press or a long press on the target, or under the control the keyboard is on for the context-menu key or Shift+F10, its cursor then on its first row. Committing a row, Escape or a press away closes it, and the keyboard goes back to what held it.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row commands:(sample_commands())
    context_menu on_activate:(|_| {})
        col slot:"target" width:280 height:120 pad:16 gap:8 fill:$theme.surface_alt radius:8
            text "Context menu"
            button label:"Logo" variant:ghost
        item key:Edit::Cut command:Sample::Cut
        item key:Edit::Copy command:Sample::Copy
        item key:Edit::Paste command:Sample::Paste disabled
        separator
        submenu label:"Share"
            item label:"Copy link"
            item label:"Email"

[play]
let target = by_text("Context menu");
canvas.secondary_click(target.clone())?;
canvas.expect(by_role(Role::MenuItem).containing("Cut"))?;
canvas.expect_expanded(by_role(Role::MenuItem).containing("Share"), false)?;
canvas.click(by_role(Role::MenuItem).containing("Copy"))?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.long_press(target)?;
canvas.expect(by_role(Role::MenuItem).containing("Cut"))?;
canvas.expect_accessible()?;

[preview "From the keyboard"]
row commands:(sample_commands())
    context_menu
        col slot:"target" width:280 height:120 pad:16 gap:8
            button label:"Logo" variant:ghost
        item command:Sample::Cut
        item command:Sample::Copy
        separator
        submenu label:"Share"
            item label:"Copy link"
            item label:"Email"

[play]
let (onward, _) = canvas.line_arrows();
let logo = by_role(Role::Button).named("Logo");
let share = by_role(Role::MenuItem).containing("Share");
canvas.tab()?;
canvas.expect_focused(logo.clone())?;
canvas.press(Key::Named(NamedKey::ContextMenu))?;
canvas.expect_expanded(share.clone(), false)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(onward))?;
canvas.expect_expanded(share.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(share.clone(), false)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_focused(logo)?;

[preview "Inside a pane" args(pane:signal(None::<NodeId>)) viewport:640x240]
col commands:(sample_commands()) pad:16
    col track_node_id:pane width:320 height:200 fill:$theme.surface_alt radius:8
        context_menu within:pane grow:1
            col slot:"target" grow:1 pad:16
                text "Context menu"
            item command:Sample::Cut
            item command:Sample::Copy

[play]
canvas.secondary_click(by_text("Context menu"))?;
canvas.expect(by_role(Role::MenuItem).containing("Cut"))?;
