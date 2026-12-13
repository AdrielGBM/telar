[logic]
use telar::preview::by_role;
use telar::{Characters, Key, LetterCase, NamedKey, Role};

const ENTER_ALL: &str = "Enter all 6 digits.";

[previews "Controls/Code input" layout:centered]
A one-time code or a PIN typed into a row of cells, a character to each, read as one field: typing moves on, Backspace moves back, and a paste or the platform's offer of a code it received fills them all. Filling the last cell runs `on_complete`; nothing submits by itself.

[preview "Default" args(code:String::new()) values(size:ControlSize::Regular) tags:[stateful] matrix:(mode size)]
code_input label:"Code input" value:code size:size on_complete:(|_| {})

[play]
let code = by_role(Role::TextInput).named("Code input");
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

[preview "Groups" args(code:String::new()) tags:[stateful] matrix:(mode dir)]
code_input label:"Verification code" groups:(vec![3, 3]) value:code

[play]
let code = by_role(Role::TextInput).named("Verification code");
canvas.expect_text("–")?;
canvas.type_text(code.clone(), "482913")?;
canvas.expect_value(code, "482913")?;

[preview "PIN" args(pin:String::new()) tags:[stateful] matrix:themes]
code_input label:"PIN" length:4 masked value:pin

[play]
let pin = by_role(Role::TextInput).named("PIN");
canvas.type_text(pin.clone(), "2580")?;
canvas.expect_no_text("2")?;
canvas.expect_text("•")?;

[preview "Letters and digits" args(code:String::new()) tags:[stateful] matrix:themes]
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

[preview "In a form" values(verified:signal(false)) tags:[stateful] matrix:themes]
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
