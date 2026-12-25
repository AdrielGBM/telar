[logic]
use crate::strings;
use telar::preview::by_role;
use telar::{
    ControlSize, HeadingLevel, Key, NamedKey, OverlayName, PressAway, Role, open_overlay,
};

const SHORTCUTS: OverlayName = OverlayName::new("shortcuts");

[previews "Overlays/Dialog" layout:centered]
A dialog centered over a scrim that dims the page, for what has to be answered before going on, opened from the control in its trigger slot or from its control. It takes the keyboard onto the first control of its body or else of its footer, or else onto the dialog itself, keeps Tab inside it, and closes with that Close, Escape or a press on the scrim, giving the keyboard back to where it was. What it holds starts over each time it opens. An alert asks for an answer instead: it has no Close, a press on the scrim leaves it up, and it is answered from its footer or turned down with Escape. Told to, a dialog stands as a drawer below on a narrow window, which a swipe down puts away, and moves between the two as the window is resized.

[preview "Default" args(open:signal(false), size:ControlSize::Regular) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
dialog open:open title:"Dialog" heading_level:HeadingLevel::Two description:"Give the file a new name." kind:DialogKind::Standard narrow_form:DialogForm::Centered size:size on_open:(|| {}) on_opened:(|| {}) on_close:(|| {})
    button slot:"trigger" label:"Dialog" size:size
    text_input label:"Name" size:size width:100%
    button slot:"footer" label:"Save" size:size on_press:(move |_| open.set(false))

[play]
let opener = by_role(Role::Button).named("Dialog");
let name = by_role(Role::TextInput).named("Name");
let dialog = by_role(Role::Dialog).named("Dialog");
let close = by_role(Role::Button).named(canvas.within(|| strings::text(strings::CLOSE)));
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_expanded(opener.clone(), true)?;
canvas.expect_action("on_open", 1)?;
canvas.expect_action("on_opened", 1)?;
canvas.expect(dialog.clone())?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Dialog"))?;
canvas.expect_focused(name.clone())?;
canvas.type_text(name.clone(), "Draft")?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(dialog.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_value(name.clone(), "")?;
canvas.expect_action("on_open", 2)?;
canvas.click(close)?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.click(opener.clone())?;
canvas.expect_action("on_open", 3)?;
canvas.expect(dialog.clone())?;
canvas.click_outside(dialog.clone())?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_action("on_close", 3)?;
canvas.click(opener.clone())?;
canvas.expect_action("on_open", 4)?;
canvas.expect_action("on_opened", 4)?;
canvas.click(by_role(Role::Button).named("Save"))?;
canvas.expect_absent(dialog)?;
canvas.expect_focused(opener)?;
canvas.expect_action("on_close", 4)?;
canvas.expect_accessible()?;

[preview "Open" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open title:"Delete “Report.pdf”?" description:"It goes to the trash, where it can be restored for 30 days."
    button slot:"trigger" label:"Delete…" tone:danger
    text "Links shared from it stop opening for everyone they were sent to."
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Delete" tone:danger on_press:(move |_| open.set(false))

[play]
let dialog = by_role(Role::Dialog).named("Delete “Report.pdf”?");
canvas.expect(dialog.clone())?;
canvas.expect_described(
    dialog.clone(),
    "It goes to the trash, where it can be restored for 30 days.",
)?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Delete"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Close"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.expect_accessible()?;

[preview "Alert" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open kind:DialogKind::Alert title:"Unsaved changes" description:"Save them before closing “Report.pdf”?" on_close:(|| {})
    button slot:"trigger" label:"Close file"
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Save" on_press:(move |_| open.set(false))

[play]
let opener = by_role(Role::Button).named("Close file");
let alert = by_role(Role::AlertDialog).named("Unsaved changes");
canvas.expect(alert.clone())?;
canvas.expect_described(alert.clone(), "Save them before closing “Report.pdf”?")?;
canvas.expect_absent(by_role(Role::Button).named("Close"))?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.expect_accessible()?;
canvas.click_outside(alert.clone())?;
canvas.expect(alert.clone())?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.expect_action("on_close", 0)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(alert.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.click(opener.clone())?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(alert.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.click(opener)?;
canvas.expect(alert)?;

[preview "Alert with an icon" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open kind:DialogKind::Alert icon:"lucide:info" tone:accent title:"Update available" description:"Version 2.4 is ready. Restart now to finish installing it?"
    button slot:"trigger" label:"Update…"
    button slot:"footer" label:"Later" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Restart" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::AlertDialog).named("Update available"))?;
canvas.expect_focused(by_role(Role::Button).named("Later"))?;
canvas.expect_accessible()?;

[preview "Destructive alert" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open kind:DialogKind::Alert title:"Delete the project?" icon:"lucide:trash" tone:danger description:"Its files, history and settings are deleted for everyone. This cannot be undone."
    button slot:"trigger" label:"Delete project…" tone:danger
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Delete" tone:danger on_press:(move |_| open.set(false))

[play]
let alert = by_role(Role::AlertDialog).named("Delete the project?");
canvas.expect(alert.clone())?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Delete"))?;
canvas.expect_absent(alert.clone())?;
canvas.click(by_role(Role::Button).named("Delete project…"))?;
canvas.expect(alert)?;

[preview "Without a Close" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open title:"Export" description:"Frame 1 as a PNG, at twice its size." close_button:false
    button slot:"trigger" label:"Export…"
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Export" on_press:(move |_| open.set(false))

[play]
let opener = by_role(Role::Button).named("Export…");
let dialog = by_role(Role::Dialog).named("Export");
canvas.expect(dialog.clone())?;
canvas.expect_absent(by_role(Role::Button).named("Close"))?;
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.expect_accessible()?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(dialog.clone())?;
canvas.click(opener.clone())?;
canvas.click_outside(dialog.clone())?;
canvas.expect_absent(dialog.clone())?;
canvas.click(opener)?;
canvas.expect(dialog)?;

[preview "A press on the scrim keeps it" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open title:"Edit the description" press_away:PressAway::Holds on_close:(|| {})
    button slot:"trigger" label:"Edit description…"
    text_input label:"Description" value:(signal("Logo for the spring campaign".to_string())) width:100%
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Save" on_press:(move |_| open.set(false))

[play]
let dialog = by_role(Role::Dialog).named("Edit the description");
canvas.expect_focused(by_role(Role::TextInput).named("Description"))?;
canvas.expect_accessible()?;
canvas.click_outside(dialog.clone())?;
canvas.expect(dialog.clone())?;
canvas.expect_action("on_close", 0)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(dialog.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.click(by_role(Role::Button).named("Edit description…"))?;
canvas.expect(dialog)?;

[preview "Asks before it discards changes" signals(editing:false, asking:false, name:String::from("Ada")) tags:[stateful] matrix:themes]
col
    dialog title:"Edit profile" open:editing on_closing:(|request| if name.peek() != "Ada" { request.hold(); asking.set(true) }) on_close:(|| {})
        button slot:"trigger" label:"Edit profile"
        text_input label:"Name" value:name width:100%
        button slot:"footer" label:"Save" on_press:(|_| editing.set(false))
    dialog kind:DialogKind::Alert title:"Discard changes?" description:"What you changed in your profile is not saved." open:asking
        button slot:"footer" label:"Keep editing" variant:outline on_press:(|_| asking.set(false))
        button slot:"footer" label:"Discard" tone:danger on_press:(|_| { asking.set(false); name.set(String::from("Ada")); editing.set(false) })

[play]
let opener = by_role(Role::Button).named("Edit profile");
let dialog = by_role(Role::Dialog).named("Edit profile");
let question = by_role(Role::AlertDialog).named("Discard changes?");
let name = by_role(Role::TextInput).named("Name");
canvas.click(opener.clone())?;
canvas.type_text(name.clone(), " Lovelace")?;
canvas.click_outside(dialog.clone())?;
canvas.expect(question.clone())?;
canvas.expect_focused(by_role(Role::Button).named("Keep editing"))?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Keep editing"))?;
canvas.expect_absent(question.clone())?;
canvas.expect_value(name.clone(), "Ada Lovelace")?;
canvas.expect_focused(name.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(dialog.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(question.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(question.clone())?;
canvas.expect_focused(dialog.clone())?;
canvas.expect_action("on_close", 0)?;
canvas.click(by_role(Role::Button).named("Close"))?;
canvas.click(by_role(Role::Button).named("Discard"))?;
canvas.expect_absent(question.clone())?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.expect_focused(opener.clone())?;
canvas.click(opener.clone())?;
canvas.expect_value(name.clone(), "Ada")?;
canvas.click_outside(dialog.clone())?;
canvas.expect_absent(question.clone())?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.click(opener)?;
canvas.type_text(name, " Lovelace")?;
canvas.click_outside(dialog)?;
canvas.expect(question)?;

[preview "Opens on itself" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open title:"What's new" initial_focus:InitialFocus::Panel
    button slot:"trigger" label:"What's new"
    text "Frames can now be nested inside one another, and their layers move with them."
    text_input label:"Feedback" width:100%
    button slot:"footer" label:"Got it" on_press:(move |_| open.set(false))

[play]
let dialog = by_role(Role::Dialog).named("What's new");
canvas.expect_focused(dialog.clone())?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Close"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Feedback"))?;

[preview "A control named for the keyboard" args(open:signal(true)) tags:[stateful] matrix:themes]
dialog open:open title:"Delete “Report.pdf”?" description:"It goes to the trash, where it can be restored for 30 days."
    button slot:"trigger" label:"Delete…" tone:danger
    checkbox label:"Also delete its earlier versions"
    button slot:"footer" label:"Cancel" variant:outline autofocus on_press:(move |_| open.set(false))
    button slot:"footer" label:"Delete" tone:danger on_press:(move |_| open.set(false))

[play]
canvas.expect_focused(by_role(Role::Button).named("Cancel"))?;
canvas.expect_accessible()?;
canvas.tab_back()?;
canvas.expect_focused(by_role(Role::CheckBox).named("Also delete its earlier versions"))?;

[preview "Long body" args(open:signal(true)) tags:[stateful] viewport:480x360 matrix:themes]
dialog open:open title:"Terms"
    button slot:"trigger" label:"Read the terms"
    for line in 0..40
        text "Paragraph {line} of a body longer than the window."
    button slot:"footer" label:"Accept" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::Dialog).named("Terms"))?;
canvas.expect(by_role(Role::Button).named("Accept"))?;
canvas.expect(by_role(Role::Button).named("Close"))?;
canvas.expect_accessible()?;

[preview "Clear of the system's bars" args(open:signal(true)) viewport:360x640 safe_area:40,0,34,0 tags:[stateful]]
dialog open:open title:"Terms"
    button slot:"trigger" label:"Read the terms"
    for line in 0..40
        text "Paragraph {line} of a body longer than the window."
    button slot:"footer" label:"Accept" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::Dialog).named("Terms"))?;
canvas.expect(by_role(Role::Button).named("Accept"))?;
canvas.expect_accessible()?;

[preview "Narrow window" args(open:signal(true)) viewport:240x320 tags:[stateful]]
dialog open:open title:"Confirm"
    button slot:"trigger" label:"Confirm…"
    text "This dialog stays inside the canvas."

[play]
canvas.expect_focused(by_role(Role::Dialog).named("Confirm"))?;
canvas.expect_accessible()?;

[preview "A drawer on a narrow window" args(open:signal(true)) viewport:360x640 tags:[stateful] matrix:themes]
dialog open:open title:"Export" description:"Frame 1 as a PNG, at twice its size." narrow_form:DialogForm::Drawer on_close:(|| {})
    button slot:"trigger" label:"Export…"
    checkbox label:"Transparent background"
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Export" on_press:(move |_| open.set(false))

[play]
let dialog = by_role(Role::Dialog).named("Export");
canvas.expect(dialog.clone())?;
canvas.expect_focused(by_role(Role::CheckBox).named("Transparent background"))?;
canvas.expect_accessible()?;
canvas.drag(
    by_role(Role::Heading(HeadingLevel::Two)).named("Export"),
    0.0,
    400.0,
)?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.click(by_role(Role::Button).named("Export…"))?;
canvas.expect(dialog.clone())?;
canvas.click_outside(dialog.clone())?;
canvas.expect_absent(dialog.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.click(by_role(Role::Button).named("Export…"))?;
canvas.expect(dialog)?;
canvas.expect_focused(by_role(Role::CheckBox).named("Transparent background"))?;

[preview "Centered on a wide window" args(open:signal(true)) viewport:800x600 tags:[stateful] matrix:themes]
dialog open:open title:"Export" description:"Frame 1 as a PNG, at twice its size." narrow_form:DialogForm::Drawer
    button slot:"trigger" label:"Export…"
    checkbox label:"Transparent background"
    button slot:"footer" label:"Cancel" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Export" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::Dialog).named("Export"))?;
canvas.expect_focused(by_role(Role::CheckBox).named("Transparent background"))?;
canvas.expect_accessible()?;

[preview "Opened by its name" tags:[stateful] matrix:themes]
col gap:12 align:center
    button label:"Keyboard shortcuts" variant:outline on_press:(|_| open_overlay(SHORTCUTS))
    dialog open:SHORTCUTS title:"Keyboard shortcuts"
        text "Press ? anywhere to open this list."

[play]
let dialog = by_role(Role::Dialog).named("Keyboard shortcuts");
canvas.expect_absent(dialog.clone())?;
canvas.click(by_role(Role::Button).named("Keyboard shortcuts"))?;
canvas.expect(dialog.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(dialog)?;
