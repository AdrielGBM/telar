[logic]
use crate::previews::sample::{Sample, sample_commands};
use crate::shared::shown_chord;
use std::time::Duration;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role, keys};

[previews "Layout/Toolbar" layout:centered]
A row of controls that is one stop in the tab order: Tab enters and leaves it, the arrows walk its items past those disabled, Enter and Space press the one the cursor is on, and a `separator` among them parts the tools across the way they run.

[preview "Default" args(snap:signal(false)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row commands:(sample_commands())
    toolbar label:"Toolbar"
        button command:Sample::Undo icon:"lucide:rotate-ccw" variant:ghost tone:ink
        button command:Sample::Redo icon:"lucide:rotate-cw" variant:ghost tone:ink disabled:true
        separator
        button label:"Snap to pixel grid" icon:"lucide:grid-3x3" selected:snap variant:ghost tone:ink
        separator
        button label:"Export" icon:"lucide:download" command:Sample::Export variant:ghost tone:ink

[play]
let snap = by_role(Role::Button).named("Snap to pixel grid");
canvas.expect(by_role(Role::Toolbar).named("Toolbar"))?;
canvas.expect(by_role(Role::Separator))?;
canvas.click(snap.clone())?;
canvas.expect_toggled(snap.clone(), true)?;
canvas.click(snap.clone())?;
canvas.expect_toggled(snap, false)?;
canvas.hover(by_role(Role::Button).named("Undo"))?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect(by_role(Role::KeyboardInput).named(shown_chord(&keys!("Mod+Z"))))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect(by_role(Role::KeyboardInput).named(shown_chord(&keys!("Mod+Shift+E"))))?;
canvas.expect_absent(by_role(Role::KeyboardInput).named(shown_chord(&keys!("Mod+Z"))))?;
canvas.expect_accessible()?;

[preview "Vertical" matrix:themes]
toolbar label:"Layers" orientation:vertical
    button label:"Add layer" icon:"lucide:plus" variant:ghost tone:ink
    button label:"Duplicate" icon:"lucide:copy" variant:ghost tone:ink
    separator
    button label:"Delete" icon:"lucide:trash" variant:ghost tone:ink

[play]
canvas.expect(by_role(Role::Toolbar).named("Layers"))?;
canvas.expect_accessible()?;
