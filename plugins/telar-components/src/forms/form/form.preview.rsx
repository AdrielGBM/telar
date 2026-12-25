[logic]
use crate::strings;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const FILL_IN: &str = "Fill in this field.";
const CHOOSE: &str = "Choose an option.";
const NOT_AN_EMAIL: &str = "Enter an email address, as name@example.com";

const TAKEN: &str = "A project with this name already exists.";

fn taken(name: &str, refused: &str) -> Option<String> {
    (!name.is_empty() && name == refused).then(|| String::from(TAKEN))
}

fn not_an_email(email: &str) -> Option<String> {
    (!email.is_empty() && !email.contains('@')).then(|| String::from(NOT_AN_EMAIL))
}

[previews "Forms/Form" layout:centered]
A form sends its fields together, and only while nothing in them is wrong: a `button` with `submit`, or Enter in a one-line text input, submits it. A required control that holds nothing is wrong on its own; what only the application knows, as a malformed address, is its field's `error`. What is wrong shows once the person leaves a field or tries to submit, and a submit that finds something wrong moves focus to the first control that is.

[preview "Default" tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
form label:"Form" on_submit:(|| {})
    field required width:300
        text_input label:"Name"
    button label:"Submit" submit

[play]
let name = by_role(Role::TextInput).named("Name");
let fill_in = canvas.within(|| strings::text(strings::FILL_IN));
canvas.expect(by_role(Role::Form).named("Form"))?;
canvas.expect_invalid(name.clone(), false)?;
canvas.expect_no_text(&fill_in)?;
canvas.click(by_role(Role::Button).named("Submit"))?;
canvas.expect_action("on_submit", 0)?;
canvas.expect_focused(name.clone())?;
canvas.expect_invalid(name.clone(), true)?;
canvas.expect_described(name.clone(), fill_in.as_str())?;
canvas.type_text(name.clone(), "Ada")?;
canvas.expect_invalid(name.clone(), false)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_submit", 1)?;

[preview "Share" signals(email:String::new()) args(access:signal(None::<&'static str>)) tags:[stateful] matrix:themes]
form label:"Share file" on_submit:(|| {})
    field required error:(not_an_email(&email.get())) width:320
        text_input label:"Email" placeholder:"name@example.com" value:email
    field required
        select label:"Access" value:access
            option value:"view" label:"Can view"
            option value:"edit" label:"Can edit"
    field description:"Sent with the invitation" width:320
        text_input label:"Message" multiline max_length:80 counter
    field
        checkbox label:"Notify me when they open it"
    button label:"Share" submit

[play]
let email = by_role(Role::TextInput).named("Email");
let access = by_role(Role::ComboBox).named("Access");
canvas.tab()?;
canvas.expect_focused(email.clone())?;
canvas.tab()?;
canvas.expect_invalid(email.clone(), true)?;
canvas.expect_text(FILL_IN)?;
canvas.expect_invalid(access.clone(), false)?;
canvas.type_text(email.clone(), "ada")?;
canvas.expect_described(email.clone(), NOT_AN_EMAIL)?;
canvas.type_text(email.clone(), "@example.com")?;
canvas.expect_invalid(email.clone(), false)?;
canvas.click(by_role(Role::Button).named("Share"))?;
canvas.expect_action("on_submit", 0)?;
canvas.expect_focused(access.clone())?;
canvas.expect_invalid(access.clone(), true)?;
canvas.expect_described(access.clone(), CHOOSE)?;
canvas.click(access.clone())?;
canvas.click(by_role(Role::Option).named("Can edit"))?;
canvas.expect_invalid(access, false)?;
canvas.type_text(
    by_role(Role::MultilineTextInput).named("Message"),
    &"a".repeat(81),
)?;
canvas.expect_text("Use at most 80 characters.")?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_no_text("Use at most 80 characters.")?;
canvas.click(by_role(Role::Button).named("Share"))?;
canvas.expect_action("on_submit", 1)?;

[preview "Refused once sent" signals(name:String::from("Atlas"), refused:String::new()) tags:[stateful] matrix:themes]
form label:"New project" on_submit:(|| if name.peek() == "Atlas" { refused.set(name.peek()) })
    field required error:(taken(&name.get(), &refused.get())) width:320
        text_input label:"Name" value:name
    button label:"Create" submit

[play]
let name = by_role(Role::TextInput).named("Name");
canvas.expect_no_text(TAKEN)?;
canvas.click(by_role(Role::Button).named("Create"))?;
canvas.expect_action("on_submit", 1)?;
canvas.expect_invalid(name.clone(), true)?;
canvas.expect_described(name.clone(), TAKEN)?;
canvas.type_text(name.clone(), " 2")?;
canvas.expect_invalid(name.clone(), false)?;
canvas.click(by_role(Role::Button).named("Create"))?;
canvas.expect_action("on_submit", 2)?;
canvas.expect_no_text(TAKEN)?;
canvas.type_text(name.clone(), "")?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_value(name.clone(), "Atlas")?;
canvas.click(by_role(Role::Button).named("Create"))?;
canvas.expect_action("on_submit", 2)?;
canvas.expect_invalid(name, true)?;
canvas.expect_accessible()?;
