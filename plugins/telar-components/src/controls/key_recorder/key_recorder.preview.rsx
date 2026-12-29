[logic]
use crate::strings;
use telar::preview::by_role;
use telar::{Key, KeySequence, Role, keys};

const DESCRIPTION: &str = "Runs wherever the keyboard is.";

[previews "Controls/Key recorder" layout:padded]
A field a shortcut is given by pressing it: it shows the one it has on key caps, takes the next keys once pressed, and hands what it recorded to whoever holds the shortcuts.

[preview "Default" args(save:signal(Some(keys!("Mod+S")))) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
key_recorder label:"Save" value:(save.get()) on_record:(move |keys| save.set(keys)) size:regular disabled:false width:300

[play]
let recorder = by_role(Role::Button).named("Save");
canvas.click(by_role(Role::Button).named(canvas.within(|| strings::text(strings::CLEAR))))?;
canvas.expect_text(&canvas.within(|| strings::text(strings::NO_SHORTCUT)))?;
canvas.expect_focused(recorder.clone())?;
canvas.click(recorder.clone())?;
canvas.expect_text(&canvas.within(|| strings::text(strings::PRESS_SHORTCUT)))?;
canvas.press_with(Key::Char('s'), "Ctrl+Shift")?;
canvas.expect_text("Shift")?;

[preview "Recording" args(open:signal(Some(keys!("Mod+O")))) tags:[stateful] matrix:themes]
key_recorder label:"Open" value:(open.get()) on_record:(move |keys| open.set(keys)) width:300

[play]
canvas.click(by_role(Role::Button).named("Open"))?;
canvas.expect_text("Press the shortcut")?;

[preview "A sequence" args(save_all:signal(None::<KeySequence>)) tags:[stateful] matrix:themes]
key_recorder label:"Save all" value:(save_all.get()) on_record:(move |keys| save_all.set(keys)) steps:2 width:300

[play]
canvas.click(by_role(Role::Button).named("Save all"))?;
canvas.press_with(Key::Char('k'), "Ctrl")?;
canvas.expect_text("Press the shortcut")?;
canvas.press(Key::Char('s'))?;
canvas.expect_no_text("Press the shortcut")?;
canvas.expect_text("S")?;

[preview "In a field" matrix:themes]
field description:DESCRIPTION required
    key_recorder label:"Find"

[play]
canvas.expect_text("No shortcut")?;

[preview "Disabled" matrix:themes]
key_recorder label:"Save" value:(Some(keys!("Mod+S"))) disabled:true width:300

[play]
canvas.expect_disabled(by_role(Role::Button).named("Save"), true)?;
