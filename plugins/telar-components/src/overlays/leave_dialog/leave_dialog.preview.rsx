[logic]
use crate::strings;
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Key, NamedKey, Role, after_settle, ask_to_leave, owner_in_force};

/// Leaves the page it is made on, as going back in an application does, and says so in `left`.
fn leaving(left: RwSignal<bool>) -> impl Fn() + Clone + 'static {
    let page = owner_in_force().expect("a page is built under an owner");
    move || {
        let go = move || left.set(true);
        if !ask_to_leave(vec![page], go) {
            go();
        }
    }
}

/// [`leaving`], done once already as the page opens.
fn left_at_once(left: RwSignal<bool>) -> impl Fn() + 'static {
    let leave = leaving(left);
    after_settle(leave.clone());
    leave
}

[previews "Overlays/Leave dialog" layout:centered]
The question a page asks before a person leaves work they would lose on it: going back, closing the window. Written beside a form with whether it has unsaved work, it draws nothing until they leave, and is then an alert whose first choice is to stay, which Escape makes too. It asks nothing once the work is saved, and offers to save it where it is told how.

[preview "Default" args(name:signal(String::from("Ana")), left:signal(false), size:ControlSize::Regular) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:12
    leave_dialog dirty:(name.with(|name| name != "Ana")) size:size
    text_input label:"Name" value:name size:size
    button label:"Leave dialog" size:size on_press:({
        let leave = leaving(left);
        move |_| leave()
    })
    if left.get()
        text "Left"

[play]
let name = by_role(Role::TextInput).named("Name");
let leave = by_role(Role::Button).named("Leave dialog");
let [title, keep, discard, save] = [
    strings::UNSAVED_CHANGES,
    strings::KEEP_EDITING,
    strings::DISCARD,
    strings::SAVE,
]
.map(|key| canvas.within(|| strings::text(key)));
let alert = by_role(Role::AlertDialog).named(title);
let keep = by_role(Role::Button).named(keep);
canvas.type_text(name.clone(), " María")?;
canvas.click(leave.clone())?;
canvas.expect(alert.clone())?;
let told = canvas.within(|| strings::text(strings::LEAVING_LOSES_CHANGES));
canvas.expect_described(alert.clone(), told.as_str())?;
canvas.expect_focused(keep.clone())?;
canvas.expect_absent(by_role(Role::Button).named(save))?;
canvas.expect_accessible()?;
canvas.click(keep.clone())?;
canvas.expect_absent(alert.clone())?;
canvas.expect_absent(by_text("Left"))?;
canvas.click(leave.clone())?;
canvas.expect(alert.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(alert.clone())?;
canvas.expect_absent(by_text("Left"))?;
canvas.click(leave)?;
canvas.expect_focused(keep)?;
canvas.click(by_role(Role::Button).named(discard))?;
canvas.expect_absent(alert)?;
canvas.expect(by_text("Left"))?;

[preview "Nothing to lose" args(left:signal(false)) tags:[stateful]]
col gap:12
    leave_dialog dirty:false
    button label:"Go back" on_press:({
        let leave = leaving(left);
        move |_| leave()
    })
    if left.get()
        text "Left"

[play]
canvas.click(by_role(Role::Button).named("Go back"))?;
canvas.expect_absent(by_role(Role::AlertDialog))?;
canvas.expect(by_text("Left"))?;

[preview "With Save" args(dirty:signal(true), left:signal(false)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)]) snapshot:start]
col gap:12
    leave_dialog dirty:dirty on_save:(move |leave: Leave| {
        dirty.set(false);
        leave.go();
    })
    button label:"Close file" on_press:({
        let leave = left_at_once(left);
        move |_| leave()
    })
    if left.get()
        text "Left"

[play]
let [title, keep, discard, save] = [
    strings::UNSAVED_CHANGES,
    strings::KEEP_EDITING,
    strings::DISCARD,
    strings::SAVE,
]
.map(|key| canvas.within(|| strings::text(key)));
let alert = by_role(Role::AlertDialog).named(title);
let save = by_role(Role::Button).named(save);
canvas.expect(alert.clone())?;
canvas.expect_focused(by_role(Role::Button).named(keep))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named(discard))?;
canvas.tab()?;
canvas.expect_focused(save.clone())?;
canvas.expect_accessible()?;
canvas.click(save)?;
canvas.expect_absent(alert)?;
canvas.expect(by_text("Left"))?;

[preview "In your words" args(left:signal(false)) tags:[stateful] matrix:themes snapshot:start]
col gap:12
    leave_dialog dirty:true title:"Close “Poster” without publishing it?" description:"The draft stays on this device, and nobody else sees it." keep_editing_label:"Back to the poster" discard_label:"Close it"
    button label:"Close file" on_press:({
        let leave = left_at_once(left);
        move |_| leave()
    })
    if left.get()
        text "Left"

[play]
let alert = by_role(Role::AlertDialog).named("Close “Poster” without publishing it?");
canvas.expect_described(
    alert,
    "The draft stays on this device, and nobody else sees it.",
)?;
canvas.expect_focused(by_role(Role::Button).named("Back to the poster"))?;
canvas.click(by_role(Role::Button).named("Close it"))?;
canvas.expect(by_text("Left"))?;
