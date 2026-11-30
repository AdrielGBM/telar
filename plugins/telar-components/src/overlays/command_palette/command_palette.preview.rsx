[logic]
use crate::Command;
use telar::preview::by_role;
use telar::{Chord, ControlSize, Key, NamedKey, Role};

fn primary(key: char) -> Chord {
    Chord::new(Key::Char(key)).with_primary()
}

fn commands() -> Vec<Command> {
    vec![
        Command::new("duplicate", "Duplicate").in_group("Edit").with_shortcut(primary('d')),
        Command::new("group", "Group selection").in_group("Edit").with_shortcut(primary('g')),
        Command::new("ungroup", "Ungroup").in_group("Edit").with_shortcut(primary('g').with_shift()),
        Command::new("dark-mode", "Toggle dark mode").in_group("View").with_keywords(["theme", "appearance"]),
        Command::new("zoom-in", "Zoom in").in_group("View").with_shortcut(primary('=')),
        Command::new("zoom-out", "Zoom out").in_group("View").with_shortcut(primary('-')),
        Command::new("export", "Export…").in_group("File").with_shortcut(primary('e').with_shift()),
        Command::new("print", "Print…").in_group("File").disabled(true),
    ]
}

fn frames() -> Vec<Command> {
    (1..=40)
        .map(|n| Command::new(format!("frame-{n}"), format!("Go to Frame {n}")))
        .collect()
}

[previews "Overlays/Command palette" layout:centered]
A dialog near the top of the window for finding a command by typing part of its name and running it, opened from the button in its trigger slot or from its control. The keyboard goes into its search field and stays there: the arrows walk the commands that match, Enter closes the palette and runs the one the cursor is on, and Escape or a press on the scrim closes it without running anything, giving the keyboard back to where it was. What was typed is cleared each time it closes.

[preview "Default" values(open:signal(false), size:ControlSize::Regular) tags:[stateful] matrix:themes]
command_palette control:open commands:(commands()) size:size on_run:(|_| {}) on_close:(|| {})
    button slot:"trigger" label:"Search commands…" size:size

[play]
let opener = by_role(Role::Button).named("Search commands…");
let palette = by_role(Role::Dialog).named("Command palette");
let field = by_role(Role::TextInput);
let duplicate = by_role(Role::Option).containing("Duplicate");
canvas.expect_absent(palette.clone())?;
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_expanded(opener.clone(), true)?;
canvas.expect(palette.clone())?;
canvas.expect_focused(field.clone())?;
canvas.expect_accessible()?;
canvas.expect_toggled(duplicate.clone(), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_toggled(by_role(Role::Option).containing("Group selection"), true)?;
canvas.expect_toggled(duplicate.clone(), false)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_toggled(duplicate.clone(), true)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_toggled(by_role(Role::Option).containing("Export…"), true)?;
canvas.expect_focused(field.clone())?;
canvas.type_text(field.clone(), "dup")?;
canvas.expect_toggled(duplicate.clone(), true)?;
canvas.expect_absent(by_role(Role::Option).containing("Zoom in"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(palette.clone())?;
canvas.expect_action("on_run", 1)?;
canvas.expect_action("on_close", 1)?;
canvas.expect_focused(opener.clone())?;
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_value(field.clone(), "")?;
canvas.expect(by_role(Role::Option).containing("Zoom in"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(palette.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.expect_focused(opener.clone())?;
canvas.click(opener.clone())?;
canvas.click_outside(palette.clone())?;
canvas.expect_absent(palette)?;
canvas.expect_focused(opener)?;
canvas.expect_action("on_close", 3)?;
canvas.expect_action("on_run", 1)?;

[preview "Open" values(open:signal(true)) tags:[stateful] matrix:themes]
command_palette control:open commands:(commands())
    button slot:"trigger" label:"Search commands…"

[play]
let palette = by_role(Role::Dialog).named("Command palette");
let field = by_role(Role::TextInput);
canvas.expect(palette.clone())?;
canvas.expect_focused(field.clone())?;
canvas.expect_text("Edit")?;
canvas.expect_text("View")?;
canvas.expect_text("File")?;
canvas.expect_toggled(by_role(Role::Option).containing("Duplicate"), true)?;
canvas.expect_disabled(by_role(Role::Option).containing("Print…"), true)?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::ListBox).named("Commands"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_toggled(by_role(Role::Option).containing("Group selection"), true)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(palette.clone())?;
canvas.click(by_role(Role::Button).named("Search commands…"))?;
canvas.type_text(field.clone(), "theme")?;
canvas.expect_toggled(by_role(Role::Option).named("Toggle dark mode"), true)?;
canvas.expect_absent(by_role(Role::Option).containing("Duplicate"))?;
canvas.click(by_role(Role::Option).named("Toggle dark mode"))?;
canvas.expect_absent(palette.clone())?;
canvas.click(by_role(Role::Button).named("Search commands…"))?;
canvas.expect_value(field, "")?;
canvas.expect(palette)?;

[preview "Filtered" values(open:signal(true), query:signal(String::from("zoom"))) tags:[stateful] matrix:themes]
command_palette control:open query:query commands:(commands())
    button slot:"trigger" label:"Search commands…"

[play]
let field = by_role(Role::TextInput);
canvas.expect_value(field.clone(), "zoom")?;
canvas.expect(by_role(Role::Option).containing("Zoom in"))?;
canvas.expect(by_role(Role::Option).containing("Zoom out"))?;
canvas.expect_absent(by_role(Role::Option).containing("Duplicate"))?;
canvas.expect_accessible()?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.click(by_role(Role::Button).named("Search commands…"))?;
canvas.expect_value(field.clone(), "")?;
canvas.expect(by_role(Role::Option).containing("Duplicate"))?;
canvas.type_text(field.clone(), "zoom")?;
canvas.expect_value(field, "zoom")?;
canvas.expect_absent(by_role(Role::Option).containing("Duplicate"))?;

[preview "No results" values(open:signal(true), query:signal(String::from("Rotate"))) tags:[stateful]]
command_palette control:open query:query commands:(commands()) on_run:(|_| {})
    button slot:"trigger" label:"Search commands…"

[play]
canvas.expect_text("No results")?;
canvas.expect_absent(by_role(Role::Option))?;
canvas.expect_absent(by_role(Role::ListBox))?;
canvas.expect_focused(by_role(Role::TextInput))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect(by_role(Role::Dialog).named("Command palette"))?;
canvas.expect_action("on_run", 0)?;
canvas.expect_accessible()?;

[preview "Long list" values(open:signal(true)) tags:[stateful] viewport:640x480]
command_palette control:open commands:(frames())
    button slot:"trigger" label:"Go to frame…"

[play]
canvas.expect_toggled(by_role(Role::Option).named("Go to Frame 1"), true)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_toggled(by_role(Role::Option).named("Go to Frame 40"), true)?;
canvas.expect_accessible()?;

[preview "Narrow window" values(open:signal(true)) viewport:240x320 tags:[stateful]]
command_palette control:open commands:(commands())
    button slot:"trigger" label:"Search commands…"

[play]
canvas.expect(by_role(Role::Dialog).named("Command palette"))?;
canvas.expect_focused(by_role(Role::TextInput))?;
canvas.expect_accessible()?;
