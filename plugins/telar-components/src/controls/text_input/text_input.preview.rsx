[logic]
use crate::shared::shown_chord;
use crate::strings;
use crate::{LabelPlacement, Mark, TextAutofill};
use telar::preview::by_role;
use telar::{AnchorAlign, EnterKey, Key, KeySequence, NamedKey, NodeId, Role, TextKind};
use telar_i18n::{Clock, Date, Iso, Length, Time, format_date};

const WRAPPED: &str = "Ring twice and leave the parcel with the neighbor at number twelve if nobody answers; the side gate is open until six.";
const RECEIPT: &str = "Only used to send your receipt.";
const ADDRESS_ERROR: &str = "Enter an address with an @.";
const HISTORY: &str = "Shown beside this version in the history.";
const LONG_NOTE: &str = "Moved the logo into the header and tightened its spacing";
const NOTE_LIMIT: usize = 40;
const NOTE_ERROR: &str = "Keep the note to 40 characters";
const SHARE_LINK: &str = "files.example.com/logo";
const PASSWORD: &str = "correct horse";
const PASSWORD_MASK: &str = "•••••••••••••";

/// Where a search of the design looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Scope {
    Layers,
    Assets,
}

impl Scope {
    fn label(self) -> &'static str {
        match self {
            Self::Layers => "Layers",
            Self::Assets => "Assets",
        }
    }
}

fn departure_day() -> Date<Iso> {
    Date::try_new_iso(2024, 3, 15).unwrap()
}

fn departure_time() -> Time {
    Time::try_new(16, 5, 0, 0).unwrap()
}

/// The day and the time picked, written as the locale writes each.
fn when(day: Option<Date<Iso>>, time: Option<Time>) -> String {
    let day = day.map(|day| format_date(day, Length::Medium));
    let time = time.map(|time| Clock::current(None).time_name(time, false));
    [day, time]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

fn address_error(typed: &str) -> Option<String> {
    match typed.is_empty() || typed.contains('@') {
        true => None,
        false => Some(String::from(ADDRESS_ERROR)),
    }
}

fn note_error(note: &str) -> Option<String> {
    (note.chars().count() > NOTE_LIMIT).then(|| String::from(NOTE_ERROR))
}

[previews "Controls/Text input" layout:centered]
A line or a few typed in place. A reader hears its label as its name and what it holds as its value; inside a `field`, the field's description and errors describe it.

[preview "Default" signals(value:String::new()) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
text_input label:"Text input" placeholder:"Type here" value:value size:regular tone:accent label_placement:LabelPlacement::Above multiline:false masked:false reveal_button_hidden:false autofill:TextAutofill::Own counter:false disabled:false width:300 on_submit:(|| {})

[play]
let input = by_role(Role::TextInput).named("Text input");
canvas.click(by_role(Role::Label).named("Text input"))?;
canvas.expect_focused(input.clone())?;
canvas.press(Key::Char('A'))?;
canvas.expect_value(input.clone(), "A")?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_text("Type here")?;
canvas.type_text(input.clone(), "Ada")?;
canvas.expect_text("Ada")?;
canvas.expect_no_text("Type here")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_submit", 1)?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_text("Ad")?;
canvas.click_outside(input)?;

[preview "Disabled" matrix:themes]
text_input label:"Name" value:(signal(String::from("Logo"))) disabled:true width:300

[play]
let name = by_role(Role::TextInput).named("Name");
canvas.expect_disabled(name, true)?;
canvas.expect_text("Logo")?;
canvas.expect_accessible()?;

[preview "Leading and trailing" signals(copied:false) matrix:themes]
text_input label:"Share link" value:(signal(String::from(SHARE_LINK))) width:300
    glyph slot:"leading" shape:Mark::External
    button slot:"trailing" label:(String::from(if $copied { "Copied" } else { "Copy" })) variant:ghost size:small on_press:(move |_| copied.set(true))

[play]
let link = by_role(Role::TextInput).named("Share link");
canvas.click(by_role(Role::Label).named("Share link"))?;
canvas.expect_focused(link.clone())?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Copy"))?;
canvas.click(by_role(Role::Button).named("Copy"))?;
canvas.expect(by_role(Role::Button).named("Copied"))?;
canvas.expect_text(SHARE_LINK)?;

[preview "Search" signals(query:String::new()) tags:[stateful] matrix:themes]
text_input label:(strings::text(strings::SEARCH)) label_hidden value:query placeholder:(strings::text(strings::SEARCH)) width:280 on_submit:(|| {}) on_clear:(|| {})
    glyph slot:"leading" shape:Mark::Search

[play]
canvas.expect_absent(by_role(Role::Button).named("Clear"))?;
canvas.type_text(by_role(Role::TextInput).named("Search"), "tree")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_submit", 1)?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.expect_action("on_clear", 1)?;
canvas.expect_absent(by_role(Role::Button).named("Clear"))?;
canvas.type_text(by_role(Role::TextInput), "list")?;
canvas.expect_focused(by_role(Role::TextInput))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_no_text("list")?;
canvas.expect_action("on_clear", 2)?;

[preview "Required with a description" matrix:themes]
field description:RECEIPT required width:300
    text_input label:"Email" placeholder:"name@example.com"

[play]
let email = by_role(Role::TextInput).named("Email");
canvas.expect_text(RECEIPT)?;
canvas.expect_described(email.clone(), RECEIPT)?;
canvas.expect_required(email.clone(), true)?;
canvas.expect_invalid(email, false)?;

[preview "Error" signals(email:String::from("ada.example.com")) tags:[stateful] matrix:themes]
field description:RECEIPT error:(address_error(&$email)) required width:300
    text_input label:"Email" value:email

[play]
let email = by_role(Role::TextInput).named("Email");
canvas.expect_text(ADDRESS_ERROR)?;
canvas.expect_text(RECEIPT)?;
canvas.expect_invalid(email.clone(), true)?;
canvas.expect_described(email.clone(), format!("{RECEIPT} {ADDRESS_ERROR}").as_str())?;
canvas.type_text(email.clone(), "@")?;
canvas.expect_no_text(ADDRESS_ERROR)?;
canvas.expect_invalid(email.clone(), false)?;
canvas.expect_described(email.clone(), RECEIPT)?;
canvas.press(Key::Named(NamedKey::Backspace))?;
canvas.expect_text(ADDRESS_ERROR)?;
canvas.expect_invalid(email, true)?;

[preview "Counted in a field" signals(note:String::from(LONG_NOTE)) tags:[stateful] matrix:themes]
field description:HISTORY error:(note_error(&$note)) width:300
    text_input label:"Version note" value:note counter max_length:NOTE_LIMIT

[play]
let note = by_role(Role::TextInput).named("Version note");
canvas.expect_text(HISTORY)?;
canvas.expect_text(NOTE_ERROR)?;
canvas.expect_text("56 / 40")?;
canvas.expect_invalid(note.clone(), true)?;
canvas.type_text(note.clone(), "")?;
canvas.press(Key::Named(NamedKey::End))?;
for _ in NOTE_LIMIT..LONG_NOTE.chars().count() {
    canvas.press(Key::Named(NamedKey::Backspace))?;
}
canvas.expect_text("40 / 40")?;
canvas.expect_no_text(NOTE_ERROR)?;
canvas.expect_invalid(note, false)?;

[preview "Multiline" matrix:themes]
text_input label:"Notes" placeholder:"Anything we should know?" multiline rows:3 max_rows:6 counter max_length:120 width:300

[play]
canvas.expect_text("Anything we should know?")?;
canvas.expect_text("0 / 120")?;
canvas.type_text(
    by_role(Role::MultilineTextInput).named("Notes"),
    "Ring twice",
)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.type_text(by_role(Role::MultilineTextInput), "Leave it by the door")?;
canvas.expect_text("31 / 120")?;
canvas.expect_no_text("Anything we should know?")?;

[preview "Multiline wrapped" signals(notes:String::from(WRAPPED)) tags:[stateful] matrix:themes]
text_input label:"Delivery notes" value:notes multiline rows:2 max_rows:6 width:300

[play]
canvas.expect_text(WRAPPED)?;
canvas.type_text(
    by_role(Role::MultilineTextInput).named("Delivery notes"),
    "",
)?;
for _ in 0..6 {
    canvas.press(Key::Named(NamedKey::ArrowDown))?;
}
canvas.press(Key::Char('!'))?;
canvas.expect_text(&format!("{WRAPPED}!"))?;

[preview "Date and time" args(frame:signal(None::<NodeId>), day:signal(Some(departure_day())), time:signal(Some(departure_time())), text:signal(when(Some(departure_day()), Some(departure_time())))) tags:[stateful] matrix:themes]
col track_node_id:frame
    text_input label:"Departure" value:text width:300
        popover slot:"trailing" label:"Departure" anchor:frame align:(AnchorAlign::Center)
            button slot:"trigger" icon:Mark::Calendar label:"Choose date and time" variant:ghost tone:ink
            date_picker label:"Date" value:day on_change:(move |picked: Date<Iso>| text.set(when(Some(picked), time.get())))
            time_input label:"Time" value:time on_change:(move |now: Option<Time>| text.set(when(day.get(), now)))

[play]
let field = by_role(Role::TextInput).named("Departure");
let choose = by_role(Role::Button).named("Choose date and time");
canvas.expect_value(field.clone(), "Mar 15, 2024, 4:05\u{202f}PM")?;
canvas.click(choose.clone())?;
canvas.expect(by_role(Role::Dialog).named("Departure"))?;
canvas.click(by_role(Role::GridCell).named("Monday, March 18, 2024"))?;
let hour = by_role(Role::SpinButton).named("Hour");
canvas.tab()?;
canvas.expect_focused(hour.clone())?;
canvas.press(Key::Char('9'))?;
canvas.press(Key::Char('3'))?;
canvas.press(Key::Char('0'))?;
canvas.expect_value(hour, 9.0)?;
canvas.click_outside(by_role(Role::Dialog).named("Departure"))?;
canvas.expect_absent(by_role(Role::Dialog))?;
canvas.expect_focused(choose)?;
canvas.expect_value(field, "Mar 18, 2024, 9:30\u{202f}PM")?;

[preview "Caption over a header" args(reply:signal(String::new())) tags:[stateful] matrix:themes]
text_input label:"Reply" value:reply multiline rows:2 width:360
    row slot:"header" align:center gap:8
        text "Replying to Dana" grow:1 shrink:1 min_width:0
        button icon:Mark::Close label:"Cancel reply" size:small variant:ghost tone:ink

[play]
let field = by_role(Role::MultilineTextInput).named("Reply");
canvas.click(by_role(Role::Label).named("Reply"))?;
canvas.expect_focused(field.clone())?;
canvas.press(Key::Char('O'))?;
canvas.press(Key::Char('k'))?;
canvas.expect_value(field.clone(), "Ok")?;
canvas.tab_back()?;
canvas.expect_focused(by_role(Role::Button).named("Cancel reply"))?;
canvas.click_outside(field)?;

[preview "Message composer" args(message:signal(String::new()), replying:signal(true)) tags:[stateful] matrix:themes]
text_input label:"Message" label_hidden placeholder:"Message" value:message multiline rows:1 max_rows:6 enter_key:EnterKey::Submits on_submit:(move || message.set(String::new())) width:360
    col slot:"header"
        if replying.get()
            row align:center gap:8
                text "Replying to Dana: are we still on for Friday?" grow:1 shrink:1 min_width:0
                button icon:Mark::Close label:"Cancel reply" size:small variant:ghost tone:ink on_press:(move |_| replying.set(false))
    row slot:"footer" align:center justify:between
        button icon:Mark::Plus label:"Attach" size:small variant:ghost tone:ink
        button label:"Send" size:small disabled:(message.with(String::is_empty)) on_press:(move |_| message.set(String::new()))

[play]
let field = by_role(Role::MultilineTextInput).named("Message");
let send = by_role(Role::Button).named("Send");
canvas.expect_text("Replying to Dana: are we still on for Friday?")?;
canvas.expect_disabled(send.clone(), true)?;
canvas.type_text(field.clone(), "Yes")?;
canvas.press_with(Key::Named(NamedKey::Enter), "Shift")?;
canvas.type_text(field.clone(), "at noon")?;
canvas.expect_value(field.clone(), "Yes\nat noon")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(field.clone(), "")?;
canvas.type_text(field.clone(), "See you then")?;
canvas.expect_disabled(send.clone(), false)?;
canvas.click(send.clone())?;
canvas.expect_value(field, "")?;
canvas.click(by_role(Role::Button).named("Cancel reply"))?;
canvas.expect_no_text("Replying to Dana: are we still on for Friday?")?;

[preview "Password" signals(password:String::from(PASSWORD)) tags:[stateful] snapshot:both matrix:themes]
text_input label:"Password" value:password masked width:300

[play]
let field = by_role(Role::TextInput).named("Password");
canvas.expect_value(field.clone(), PASSWORD_MASK)?;
canvas.expect_no_text(PASSWORD)?;
canvas.click(by_role(Role::Label).named("Password"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Show password"))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_focused(by_role(Role::Button).named("Hide password"))?;
canvas.expect_value(field.clone(), PASSWORD)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_value(field.clone(), PASSWORD_MASK)?;
canvas.click(by_role(Role::Button).named("Show password"))?;
canvas.expect_text(PASSWORD)?;
canvas.expect_accessible()?;

[preview "Password never shown" signals(password:String::from(PASSWORD)) tags:[stateful]]
text_input label:"Password" value:password masked reveal_button_hidden width:300

[play]
let field = by_role(Role::TextInput).named("Password");
canvas.expect_value(field.clone(), PASSWORD_MASK)?;
canvas.click(by_role(Role::Label).named("Password"))?;
canvas.expect_focused(field.clone())?;
canvas.expect_absent(by_role(Role::Button))?;
canvas.expect_no_text(PASSWORD)?;
canvas.expect_accessible()?;

[preview "Kinds of text" matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
col gap:12 width:300
    text_input label:"Email" text_kind:TextKind::Email placeholder:"name@example.com"
    text_input label:"Website" text_kind:TextKind::Url placeholder:"example.com"
    text_input label:"Phone" text_kind:TextKind::Phone placeholder:"+1 555 0100"
    text_input label:"Rotation" text_kind:TextKind::Number placeholder:"0"

[play]
canvas.type_text(by_role(Role::TextInput).named("Email"), "ada@example.com")?;
canvas.type_text(by_role(Role::TextInput).named("Phone"), "+1 555 0123")?;
canvas.type_text(by_role(Role::TextInput).named("Rotation"), "-45")?;
canvas.expect_value(by_role(Role::TextInput).named("Email"), "ada@example.com")?;
canvas.expect_value(by_role(Role::TextInput).named("Rotation"), "-45")?;
canvas.expect_text("example.com")?;
canvas.expect_accessible()?;

[preview "Fixed text at the ends" signals(site:String::from("logo"), price:String::from("12")) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
col gap:12 width:300
    text_input label:"Website" text_kind:TextKind::Url value:site
        text "https://" slot:"leading"
        text ".example.com" slot:"trailing"
    text_input label:"Price" value:price
        text "US$" slot:"leading"
        text "/ month" slot:"trailing"

[play]
let site = by_role(Role::TextInput).named("Website");
canvas.expect_text("https://")?;
canvas.expect_text(".example.com")?;
canvas.type_text(site.clone(), "-refresh")?;
canvas.expect_value(site, "logo-refresh")?;
canvas.expect_accessible()?;

[preview "A shortcut" matrix:themes]
text_input label:"Find layers" label_hidden placeholder:"Find layers" width:300
    glyph slot:"leading" shape:Mark::Search
    kbd slot:"trailing" shortcut:"Mod+K"

[play]
canvas.expect(by_role(Role::KeyboardInput).named(shown_chord(&KeySequence::from("Mod+K"))))?;
canvas.type_text(by_role(Role::TextInput).named("Find layers"), "Logo")?;
canvas.expect_value(by_role(Role::TextInput).named("Find layers"), "Logo")?;
canvas.expect_accessible()?;

[preview "A menu in the frame" args(scope:signal(Scope::Layers)) tags:[stateful] matrix:themes]
text_input label:"Search" label_hidden placeholder:"Search" width:320
    glyph slot:"leading" shape:Mark::Search
    menu slot:"trailing" on_activate:(move |picked: Scope| scope.set(picked))
        button slot:"trigger" label:(scope.get().label()) variant:ghost tone:ink size:small
        item key:Scope::Layers label:"Layers"
        item key:Scope::Assets label:"Assets"

[play]
let trigger = by_role(Role::Button).named("Layers");
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Search"))?;
canvas.tab()?;
canvas.expect_focused(trigger.clone())?;
canvas.click(trigger)?;
canvas.click(by_role(Role::MenuItem).containing("Assets"))?;
canvas.expect(by_role(Role::Button).named("Assets"))?;
canvas.expect_accessible()?;

[preview "Checking what was typed" signals(name:String::from("Logo refresh")) tags:[stateful] matrix:themes]
text_input label:"Project name" value:name width:300
    spinner slot:"trailing" label:"Checking the name" label_hidden

[play]
canvas.expect(by_role(Role::ProgressBar).named("Checking the name"))?;
canvas.expect_value(
    by_role(Role::TextInput).named("Project name"),
    "Logo refresh",
)?;
canvas.expect_accessible()?;

[preview "A button beside it" args(email:signal(String::new()), invited:signal(Vec::<String>::new())) tags:[stateful] matrix:themes]
col gap:8 width:360
    row gap:8 align:end
        text_input label:"Invite by email" text_kind:TextKind::Email value:email placeholder:"name@example.com" grow:1
                on_submit:(move || { invited.update(|sent| sent.push(email.get())); email.set(String::new()); })
        button label:"Invite" on_press:(move |_| { invited.update(|sent| sent.push(email.get())); email.set(String::new()); })
    for person in invited.get()
        text "Invited {person}"

[play]
let email = by_role(Role::TextInput).named("Invite by email");
canvas.type_text(email.clone(), "dana@example.com")?;
canvas.click(by_role(Role::Button).named("Invite"))?;
canvas.expect_text("Invited dana@example.com")?;
canvas.type_text(email.clone(), "ada@example.com")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Invited ada@example.com")?;
canvas.expect_value(email, "")?;
canvas.expect_accessible()?;

[preview "Side by side in a grid" matrix:themes]
grid cols:2 gap:12 width:320
    text_input label:"X" text_kind:TextKind::Number value:(signal(String::from("120")))
    text_input label:"Y" text_kind:TextKind::Number value:(signal(String::from("48")))
    text_input label:"Width" text_kind:TextKind::Number value:(signal(String::from("1280")))
    text_input label:"Height" text_kind:TextKind::Number value:(signal(String::from("720")))

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("X"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Y"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Width"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Height"))?;
canvas.expect_accessible()?;

[preview "Joined to buttons" matrix:themes]
joined label:"Share link"
    text_input label:"Share link" label_hidden value:(signal(String::from(SHARE_LINK))) width:240
    button label:"Copy link" variant:outline
    button label:"Open link" icon:Mark::External variant:outline

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Share link"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Copy link"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Open link"))?;
canvas.expect_accessible()?;
