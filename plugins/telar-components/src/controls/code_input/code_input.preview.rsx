[logic]
use crate::LabelPlacement;
use std::rc::Rc;
use telar::preview::by_role;
use telar::{BorderRadius, Characters, Key, LetterCase, NamedKey, RectStyle, Role};

const ENTER_ALL: &str = "Enter all 6 digits.";

fn square_cells() -> telar::Handler<fn(telar::RectStyle, telar::Rect) -> telar::RectStyle> {
    telar::Handler::from(|style: RectStyle, _: telar::Rect| {
        style.with_radius(BorderRadius::all(2.0))
    })
}

[previews "Controls/Code input" layout:centered]
A one-time code or a PIN typed into a row of cells, a character to each, read as one field: typing moves on, Backspace moves back, and a paste or the platform's offer of a code it received fills them all. Leaving every cell filled runs `on_complete`; nothing submits by itself.

[preview "Default" signals(code:String::new()) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
code_input label:"Code input" value:code size:regular tone:accent label_placement:LabelPlacement::Above label_hidden:false disabled:false on_complete:(|_| {})

[play]
let code = by_role(Role::TextInput).named("Code input");
canvas.click(by_role(Role::Label).named("Code input"))?;
canvas.expect_focused(code.clone())?;
canvas.press(Key::Char('7'))?;
canvas.expect_value(code.clone(), "7")?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_value(code.clone(), "")?;
canvas.click_outside(code.clone())?;
canvas.expect_text("Code input")?;
canvas.tab()?;
canvas.expect_focused(code.clone())?;
canvas.type_text(code.clone(), "12a3")?;
canvas.expect_value(code.clone(), "123")?;
canvas.type_text(code.clone(), "45678")?;
canvas.expect_value(code.clone(), "123456")?;
canvas.expect_action("on_complete", 1)?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_value(code.clone(), "12345")?;
canvas.press(Key::Char('0'))?;
canvas.expect_action("on_complete", 2)?;

[preview "Groups" signals(code:String::new()) tags:[stateful] matrix:themes]
code_input label:"Verification code" groups:(vec![3, 3]) value:code

[play]
let code = by_role(Role::TextInput).named("Verification code");
canvas.expect_text("–")?;
canvas.type_text(code.clone(), "482913")?;
canvas.expect_value(code, "482913")?;

[preview "PIN" signals(pin:String::new()) tags:[stateful] matrix:themes]
code_input label:"PIN" length:4 secret value:pin

[play]
let pin = by_role(Role::TextInput).named("PIN");
canvas.type_text(pin.clone(), "2580")?;
canvas.expect_no_text("2")?;
canvas.expect_text("•")?;

[preview "Letters and digits" signals(code:String::new()) tags:[stateful] matrix:themes]
code_input label:"Recovery code" length:8 characters:Characters::LettersAndDigits letter_case:LetterCase::Upper
        value:code

[play]
let code = by_role(Role::TextInput).named("Recovery code");
canvas.type_text(code.clone(), "k7-qX 9")?;
canvas.expect_value(code, "K7QX9")?;

[preview "Disabled" matrix:themes]
code_input label:"Code input" value:(signal(String::from("123"))) disabled

[play]
canvas.expect_disabled(by_role(Role::TextInput).named("Code input"), true)?;

[preview "In a form" args(verified:signal(false)) tags:[stateful] matrix:themes]
form label:"Sign in" on_submit:(move || verified.set(true))
    field required description:"Sent to the phone ending in 42"
        code_input label:"Verification code"
    button label:"Verify" submit
    if verified.get()
        text "Verified"

[play]
let code = by_role(Role::TextInput).named("Verification code");
canvas.expect_required(code.clone(), true)?;
canvas.type_text(code.clone(), "123")?;
canvas.click(by_role(Role::Button).named("Verify"))?;
canvas.expect_no_text("Verified")?;
canvas.expect_focused(code.clone())?;
canvas.expect_invalid(code.clone(), true)?;
canvas.expect_described(
    code.clone(),
    format!("Sent to the phone ending in 42 {ENTER_ALL}").as_str(),
)?;
canvas.type_text(code.clone(), "456")?;
canvas.expect_invalid(code.clone(), false)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Verified")?;

[preview "Caption beside, with a note" signals(code:String::new()) tags:[stateful] matrix:themes]
code_input label:"Backup code" label_placement:LabelPlacement::Beside length:4 tone:success value:code
        style:(square_cells())
    tag slot:"label_note" label:"Optional" variant:soft size:small

[play]
let code = by_role(Role::TextInput).named("Backup code");
canvas.click(by_role(Role::Label).named("Backup code"))?;
canvas.expect_focused(code.clone())?;
canvas.press(Key::Char('5'))?;
canvas.expect_value(code.clone(), "5")?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_value(code.clone(), "")?;
canvas.expect_text("Backup code")?;
canvas.expect_described(code.clone(), "Optional")?;
canvas.type_text(code.clone(), "90")?;
canvas.click(code.clone())?;
canvas.expect_value(code, "90")?;
