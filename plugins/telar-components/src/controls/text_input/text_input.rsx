[logic]
use crate::LabelPlacement;
use std::rc::Rc;

use crate::ButtonProps;
use crate::forms::field::context::MissingValue;
use crate::forms::form::context::FormContext;
use crate::layout::control_part::control_part::ControlPartContext;
use crate::shared;
use crate::shared::field_member::FieldMember;
use crate::strings;
use telar::{
    Autofill, Binding, BoxText, ConsumedKeys, ControlSize, EnterKey, FocusId, Key, Lines,
    ModifiersState, PasteAnswer, PasteRequest, SizeDimension, TabKey, TextKind, TextWrap, Tone,
    Variant, use_membership,
};

/// What a [`text_input`] lets the platform offer to fill it with, from what it keeps of the person: a password manager, a browser's or a phone's saved details.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum TextAutofill {
    /// The person's own value of the field's kind: their email address, web address or phone number for a [`TextKind::Email`], [`TextKind::Url`] or [`TextKind::Phone`] field, and the password they sign in with for a [`secret`](TextInputProps::secret) one. Nothing for any other field, which has no value of the person's to offer.
    #[default]
    Own,
    /// A password being chosen, for signing up or changing it: a password manager offers to make one up and keeps it. Only a [`secret`](TextInputProps::secret) input takes it; any other is an error when it is built.
    NewPassword,
    /// Nothing: for a field asking for someone else's address, a colleague's being invited, where the person's own would be wrong.
    Off,
}

/// An input's width in ems when the theme names none: room for a sentence-long value.
pub(crate) const WIDTH_EMS: f32 = 21.5;

/// How many lines an input of several lines shows when its call names none.
const ROWS: u32 = 3;

/// A text input's own tokens, which an application's theme supplies through a `#[theme(extension)]` field, and the paint and spacing of every [`input_frame`](crate::input_frame), so a field an application builds from one looks as a text input does.
///
/// Every field left `None` follows the theme role named beside it, read when the input paints and lays out, so a theme that moves the role still moves every input it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TextInputTokens {
    /// Corner radius. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Space between the frame and the text at the regular size, scaled with the input's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Width of the frame. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
    /// The width an input takes where what holds it leaves the room, at the regular size, scaled with the input's text: narrower where it does not, and as its call places it (`width:100%`). `None` is 21.5 ems of the document's text.
    pub width: Option<f32>,
}

impl TextInputTokens {
    /// The width an input of `size` takes where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

/// A labeled, bordered input for text, with an optional caption stacked above it, outside the box, and an optional count of what was typed under it. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid; the field's texts line up with the box, and its count ends their first line. The field is then the box its call places, at the text input's width. Inside a [`field_group`](crate::field_group), it is disabled while the group is, as its own [`disabled`](Self::disabled) makes it.
///
/// One line by default: the `Input` primitive in a framed box one control tall, where Enter runs [`on_submit`](Self::on_submit) and a value longer than the box scrolls sideways under it, keeping the caret in view. [`multiline`](Self::multiline) makes it several lines in the same frame, around an `Input` primitive of several lines: `rows` lines tall, growing with the rows what is typed takes up to `max_rows` and scrolling past that with the caret kept in view; Enter breaks the line unless [`enter_key`](Self::enter_key) sends it, and a line longer than the box wraps onto the next row as an HTML `<textarea>` does, unless `text_wrap` says otherwise.
///
/// [`secret`](Self::secret) makes it a password: a dot drawn for each character, nothing of it copied or cut out, and a button at the end of the frame that shows what was typed and hides it again, which [`reveal_button_hidden`](Self::reveal_button_hidden) leaves out. [`text_kind`](Self::text_kind) says what kind of text it takes, an email address, a web address, a phone number or a number, for which a phone raises the keyboard that types it and the platform offers what it knows to fill it with.
pub struct Props {
    /// What the field holds, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), bound both ways. `None` (the default) is a field that keeps its own text, starting empty.
    #[props(some, into, default)]
    pub value: Option<Binding<String>>,
    /// Muted text shown in the box while `value` is empty.
    #[props(into, default)]
    pub placeholder: Reactive<String>,
    /// A small caption stacked above the box, and what a reader calls the input. With `label_hidden` it is not drawn and still names the input.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the frames line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. Not part of the name a reader calls it by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears, for an input whose meaning the place around it already shows: a search box beside its mark. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the input is drawn: its height, padding, text, caption and counter, and the width it takes where what holds it leaves the room, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Several lines rather than one: Enter breaks the line instead of submitting, unless [`enter_key`](Self::enter_key) says otherwise, and the box is `rows` lines tall. Off by default.
    #[props(default)]
    pub multiline: bool,
    /// What Enter does in a [`multiline`](Self::multiline) input: break the line (the default), or run [`on_submit`](Self::on_submit) with Shift+Enter breaking it, as a message composer sends. Where a finger is what a person points with, an on-screen keyboard has no Shift+Enter, so Enter breaks the line there and the control beside the input sends; while an input method composes, Enter is its own and does neither. An input of one line always submits on Enter.
    #[props(default)]
    pub enter_key: EnterKey,
    /// Hides what is typed, a dot drawn in place of each character, for a password: what is held is never copied or cut out of the input, and a ghost button at the end of the frame, after any [`on_clear`](Self::on_clear) button, shows it and hides it again, named "Show password" or "Hide password" for what it will do and drawn as an eye, open or struck through. The button is a Tab stop after the line, and keeps the keyboard when pressed. [`reveal_button_hidden`](Self::reveal_button_hidden) leaves the button out. One line only: a [`multiline`](Self::multiline) input that is secret is an error when the input is built.
    #[props(default)]
    pub secret: bool,
    /// Leaves out the button that shows what a [`secret`](Self::secret) input holds, so nothing shows it: a lock screen, where one press would put the password on the screen. Off by default.
    #[props(default)]
    pub reveal_button_hidden: bool,
    /// What kind of text it takes, for which a platform raises the keyboard that types it: one with an `@` for [`TextKind::Email`], one for addresses for [`TextKind::Url`], a dial pad for [`TextKind::Phone`], the digits for [`TextKind::Digits`] and [`TextKind::Decimal`], and a keyboard with a minus for [`TextKind::Number`]. Every kind but [`TextKind::Text`] reads left to right on a right-to-left page too, so `https://` stays at its start: its line and what stands at its ends, the clear button and fixed text among them, are laid out left to right, while its caption and frame keep the page's direction, and its `placeholder`, being words, reads in the direction of its own first letter, an Arabic one from the right. Any character still goes in: the kind checks nothing.
    #[props(default)]
    pub text_kind: TextKind,
    /// What the platform may offer to fill it with: by default the person's own value of its kind, their email address, web address or phone number, or the password they sign in with while [`secret`](Self::secret); [`TextAutofill::NewPassword`] for a secret input choosing a password, which a password manager offers to make up; [`TextAutofill::Off`] for a field asking for someone else's.
    #[props(default)]
    pub autofill: TextAutofill,
    /// How many lines tall a [`multiline`](Self::multiline) input is with nothing in it. Three by default.
    #[props(default = ROWS)]
    pub rows: u32,
    /// How many lines tall a [`multiline`](Self::multiline) input grows to as lines are typed before it scrolls. `None` (the default) keeps it at `rows`; fewer than `rows` is an error when the input is built.
    #[props(some, default)]
    pub max_rows: Option<u32>,
    /// Whether a line longer than a [`multiline`](Self::multiline) input wraps onto the next row ([`TextWrap::Wrap`], the default) or stays whole and scrolls sideways. An input of one line never wraps.
    #[props(default)]
    pub text_wrap: TextWrap,
    /// Shows how many characters were typed, at the end of the line under the box: beside the description and errors of a [`field`](crate::field) around it. Off by default.
    #[props(default)]
    pub counter: bool,
    /// The count the counter measures against, shown beside it and drawn in the theme's error color once it is passed. `None` (the default) names no limit. Typing past it is not refused: the counter says so, and in a [`field`](crate::field) it is an error of the field's, which keeps a [`form`](crate::form) from being submitted.
    #[props(some, default)]
    pub max_length: Option<usize>,
    /// What sits in the frame before the line typed into, in the input's ink: a mark, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide. A text there, fixed text such as `https://`, reads in the direction its own first letter is written in, and in a field of a [`text_kind`](Self::text_kind) that reads left to right it stands at the field's left on a right-to-left page too, as the field's start.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the line typed into, in the input's ink: a mark, an `icon`, or a control such as a `button`, which stands far enough from the line to be found across [`MIN_TARGET`](telar::MIN_TARGET). Placed as [`leading`](Self::leading) is, at the other end. A control in either slot is built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: Children,
    /// What stands inside the frame above the lines typed into, across its whole width: the message being replied to, the files about to be sent. A control there is a member of the frame as one in [`leading`](Self::leading) is.
    #[props(default)]
    pub header: Children,
    /// What stands inside the frame below the lines typed into, across its whole width: the buttons a message composer attaches and sends with. A control there is a member of the frame as one in [`leading`](Self::leading) is.
    #[props(default)]
    pub footer: Children,
    /// What the field's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which its caret and selection are drawn in. The typed text keeps the ink of the region around it. Without one the caret takes the text's own color and the selection the theme's `selection` band, as static text's does.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// Fires with the whole text each time the person changes it: typing, deleting, pasting, an input method committing, a reader setting it, or the clear button.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(String)>>,
    /// Runs when Enter is pressed while an input of one line is focused, or a [`multiline`](Self::multiline) one whose [`enter_key`](Self::enter_key) sends; any other multiline input breaks the line instead. `None` (the default) inside a [`form`](crate::form) submits the form.
    #[props(some, default)]
    pub on_submit: Option<Handler>,
    /// Gives the input a way to empty itself, for a query or a filter that is typed again from nothing: while it holds text, a small `button` with the Close mark named "Clear" at the end of the frame, and Escape in the input; each empties `value`, runs this, and leaves the keyboard in the line. The button is no Tab stop, since Escape does what it does from the keyboard; a reader finds it by its name and presses it. With nothing left to clear, Escape leaves the input as it would without one. `None` (the default) draws no clear button, and Escape does nothing of the input's own.
    #[props(some, default)]
    pub on_clear: Option<Handler>,
    /// Whether the input is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, pointer or assistive press, is skipped by Tab, is announced as disabled, and draws muted: its frame, its text and what its slots hold.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Hears the keys pressed while the field holds the keyboard, before the field acts on it; answering `true` takes the key from the field. What a field that walks a list of suggestions under it needs: the arrows and Enter are keys a focused field keeps for itself. It is offered only those and the ones [`consumes_keys`](Self::consumes_keys) names.
    #[props(some, default)]
    pub on_key: Option<InputKeyHandler>,
    /// The keys and chords [`on_key`](Self::on_key) answers on top of those a field keeps (what it types and edits with, Enter, Escape and the clipboard chords): the hook is offered no other key, so one that accepts a suggestion on Tab names `ConsumedKeys::TAB` here.
    #[props(default)]
    pub consumes_keys: ConsumedKeys,
    /// Hears the paste about to happen, with the pasted text, the input's current text and the byte range the paste replaces, however it was asked for (the shortcut or, where the target reports it, a menu or a middle click; see `docs/keyboard.md`), and answers [`PasteAnswer::Insert`] with the text to put in place of the selection or [`PasteAnswer::HandledByApp`] when the application took the paste itself and nothing is inserted. `None` (the default) inserts what was pasted. A paste it transforms is one change of `value`.
    #[props(some, default)]
    pub on_paste: Option<InputPasteHandler>,
    /// The suggestion a field like that has its cursor on, so a reader announces it while the keyboard stays in the field. `None` (the default) points at nothing.
    #[props(some, default)]
    pub active_descendant: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    /// The list of suggestions such an input opens, so a reader is told where they are and the row [`active_descendant`](Self::active_descendant) names is looked for in it. `None` (the default) names none.
    #[props(some, default)]
    pub controls: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    /// Amends the paint of the framed box — the input's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Receives the id the editor typed into holds in the tab order, once the input exists, and is emptied when the input goes. For the caller that has to take the keyboard to the input later, as `track_focus_id:$sig` does on an `input`.
    #[props(some, into, default)]
    pub track_focus_id: Option<RwSignal<Option<FocusId>>>,
}

/// What [`TextInputProps::on_key`] is called with: the key and the modifiers held with it.
pub type InputKeyHandler = Rc<dyn Fn(&Key, ModifiersState) -> bool>;

/// What [`TextInputProps::on_paste`] is called with: the pasted text, the input's current text and the range of it the paste replaces.
pub type InputPasteHandler = Rc<dyn for<'a> Fn(PasteRequest<'a>) -> PasteAnswer>;

/// Which of a field's boxes is the item its call places, and so the one that takes [`TextInputTokens::width`] as its preferred width: the frame alone, the caption's column around it, or the column that also holds the count under it; or none of them, inside a [`field`](crate::field) that is placed at that width in their stead. Every box inside the one placed takes the width of the box around it.
#[derive(Clone, Copy, PartialEq)]
enum Placed {
    Frame,
    Captioned,
    Counted,
    Wrapped,
}

impl Placed {
    fn of(wrapped: bool, captioned: bool, counted: bool) -> Self {
        match (wrapped, captioned, counted) {
            (true, _, _) => Self::Wrapped,
            (false, _, true) => Self::Counted,
            (false, true, false) => Self::Captioned,
            (false, false, false) => Self::Frame,
        }
    }
}

/// What the trailing slot holds: the clear button while there is text to clear, the button that shows a secret input's text while `shown` is passed, then the caller's own.
fn trailing_with_own(
    trailing: Children,
    clear: Option<Handler>,
    shown: Option<RwSignal<bool>>,
    value: Binding<String>,
    line: RwSignal<Option<FocusId>>,
) -> Children {
    Children::new(move || {
        let mut built = match &clear {
            Some(clear) => vec![cleared_by(value.clone(), clear.clone(), line)?],
            None => Vec::new(),
        };
        if let Some(shown) = shown {
            built.push(revealed_by(shown)?);
        }
        built.extend(trailing.build()?);
        Ok(built)
    })
}

/// The button that shows a secret input's text and hides it again: a small ghost `button` named for what it will do, "Show password" or "Hide password", drawn as an open eye or one struck through. Its picture is redrawn in place, so the button keeps the keyboard as it changes.
fn revealed_by(shown: RwSignal<bool>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let eye = Children::one(move || {
        shared::mark(
            shared::MarkProps::props()
                .name(Reactive::of(move || match shown.get() {
                    true => shared::Mark::EyeStruck,
                    false => shared::Mark::Eye,
                }))
                .size(ControlSize::Small)
                .build(),
        )
    });
    crate::button(
        ButtonProps::props()
            .label(Reactive::of(move || match shown.get() {
                true => strings::text(strings::HIDE_PASSWORD),
                false => strings::text(strings::SHOW_PASSWORD),
            }))
            .icon(shared::IconContent::drawn(eye))
            .size(ControlSize::Small)
            .variant(Variant::Ghost)
            .tone(Tone::Ink)
            .on_press(move |_| shown.update(|shown| *shown = !*shown))
            .build(),
    )
}

/// The clear button, shown while `value` holds text: a small ghost `button` with the Close mark, named "Clear", which runs `clear` and hands the keyboard back to the line typed into, as Escape in the input does. A part of the input ([`ControlPartContext`]) rather than a Tab stop, since Escape does from the keyboard what it does.
fn cleared_by(
    value: Binding<String>,
    clear: Handler,
    line: RwSignal<Option<FocusId>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    shared::shown_while(
        move || value.with(|text| !text.is_empty()),
        LayoutStyle::row(),
        move || {
            let clear = clear.clone();
            let mut built = Children::one(move || {
                let clear = clear.clone();
                crate::button(
                    ButtonProps::props()
                        .label(Reactive::of(|| strings::text(strings::CLEAR)))
                        .icon(shared::Mark::Close)
                        .size(ControlSize::Small)
                        .variant(Variant::Ghost)
                        .tone(Tone::Ink)
                        .on_press(move |_| {
                            clear.run();
                            if let Some(id) = line.peek() {
                                telar::focus::pass_to(id);
                            }
                        })
                        .build(),
                )
            })
            .build_with_membership(ControlPartContext)?;
            Ok(built.remove(0))
        },
    )
}

/// `on_key` with Escape emptying `value` through `clear` while it holds text, once `on_key` has heard it and left it.
fn escape_clears(
    on_key: Option<InputKeyHandler>,
    value: Binding<String>,
    clear: Handler,
) -> InputKeyHandler {
    Rc::new(move |key: &Key, modifiers: ModifiersState| {
        if on_key.as_ref().is_some_and(|hook| hook(key, modifiers)) {
            return true;
        }
        let escape = matches!(key, Key::Named(telar::NamedKey::Escape));
        if escape && value.with(|text| !text.is_empty()) {
            clear.run();
            return true;
        }
        false
    })
}

/// How many characters `value` holds, against `max` where there is one, drawn in [`shared::error_ink`] once it is past `max`.
fn counted(
    size: ControlSize,
    value: Binding<String>,
    max: Option<usize>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let count: Rc<dyn Fn() -> usize> = Rc::new(move || value.with(|text| text.chars().count()));
    let over = {
        let count = Rc::clone(&count);
        move || max.is_some_and(|max| count() > max)
    };
    let shown = {
        let count = Rc::clone(&count);
        move || match max {
            None => count().to_string(),
            Some(max) => format!("{} / {max}", count()),
        }
    };
    let said = move || {
        let n = count().to_string();
        match max {
            None => strings::text_with(strings::CHARACTERS, &[("count", &n)]),
            Some(max) => strings::text_with(
                strings::CHARACTERS_OF,
                &[("count", &n), ("max", &max.to_string())],
            ),
        }
    };
    let text = Text::declaring(shown, LayoutStyle::new().shrink(0.0), move |t| {
        let text = shared::quiet(size, t, shared::CAPTION_RATIO);
        if over() {
            text.with_color(shared::error_ink())
        } else {
            text
        }
    })?
    .a11y_label(said);
    Ok(box_item(text))
}

/// An input box's paint before the caller's amendment.
pub(crate) fn frame() -> RectStyle {
    let tokens = TextInputTokens::current();
    RectStyle::default()
        .with_fill(shared::surface_alt())
        .with_border(Border::uniform(
            shared::control_border(),
            tokens.border_width(),
        ))
        .with_radius(BorderRadius::all(tokens.radius()))
}

if let Some(max_rows) = props.max_rows.filter(|max_rows| *max_rows < props.rows) {
    return Err(LayoutError::Engine(format!(
        "text_input: it grows to {max_rows} rows, fewer than the {} it starts at",
        props.rows
    )));
}
if props.secret && props.multiline {
    return Err(LayoutError::Engine(String::from(
        "text_input: a secret input is one line, and this one is multiline",
    )));
}
let size = props.size;
let label_note: RwSignal<Option<telar::NodeId>> = signal(None);
let multiline = props.multiline;
let rows = props.rows.max(1);
let max_rows = props.max_rows.unwrap_or(props.rows).max(rows);
let lines = match multiline {
    false => Lines::One,
    true => Lines::Several {
        wrap: props.text_wrap,
        tab_key: TabKey::MovesFocus,
        enter_key: props.enter_key,
    },
};
let kind = props.text_kind;
let autofill = match (props.autofill, props.secret, kind) {
    (TextAutofill::Off, _, _) => Autofill::Off,
    (TextAutofill::NewPassword, true, _) => Autofill::NewPassword,
    (TextAutofill::NewPassword, false, _) => {
        return Err(LayoutError::Engine(String::from(
            "text_input: a new password is offered to a secret input, and this one is not secret",
        )));
    }
    (TextAutofill::Own, true, _) => Autofill::CurrentPassword,
    (TextAutofill::Own, false, TextKind::Email) => Autofill::Email,
    (TextAutofill::Own, false, TextKind::Url) => Autofill::Url,
    (TextAutofill::Own, false, TextKind::Phone) => Autofill::Phone,
    (TextAutofill::Own, false, _) => Autofill::Off,
};
let shown = signal(false);
let value: Binding<String> = props
    .value
    .clone()
    .unwrap_or_else(|| signal(String::new()).into());
let value = match props.on_change.clone() {
    Some(on_change) => value.on_set(move |text: &String| on_change.run(text.clone())),
    None => value,
};
let member = FieldMember::find();
let disabled = member.disabled(props.disabled.clone());
let name = {
    let label = props.label.clone();
    move || label.get()
};
let hint = {
    let placeholder = props.placeholder.clone();
    move || placeholder.get()
};
let line: RwSignal<Option<FocusId>> = props.track_focus_id.unwrap_or_else(|| signal(None));
let lines_text = signal(BoxText::initial());
let clear = props.on_clear.clone().map(|on_clear| {
    let value = value.clone();
    Handler::from(move || {
        value.set(String::new());
        on_clear.run();
    })
});
let leads = props.leading.is_handed();
let reveals = props.secret && !props.reveal_button_hidden;
let trails = props.trailing.is_handed() || clear.is_some() || reveals;
let slotted = leads || trails;
let leading = FieldMember::slot(&props.leading);
let trailing = FieldMember::slot(&match trails {
    true => trailing_with_own(
        props.trailing.clone(),
        clear.clone(),
        reveals.then_some(shown),
        value.clone(),
        line,
    ),
    false => Children::default(),
});
let header = FieldMember::slot(&props.header);
let footer = FieldMember::slot(&props.footer);
let keys = match &clear {
    Some(clear) => Some(escape_clears(
        props.on_key.clone(),
        value.clone(),
        clear.clone(),
    )),
    None => props.on_key.clone(),
};
let has_caption = !props.label_hidden;
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let placed = Placed::of(member.in_field(), has_caption, props.counter);
member.prefers_width(move || TextInputTokens::current().width(size));
let count = {
    let value = value.clone();
    Children::one(move || counted(size, value.clone(), props.max_length))
};
{
    let (held, empty) = (value.clone(), value.clone());
    member.holds(move || held.get());
    member.missing_when(MissingValue::Text, move || empty.with(String::is_empty));
    if let Some(max) = props.max_length {
        let value = value.clone();
        member.rejects(move || {
            (value.with(|text| text.chars().count()) > max)
                .then(|| strings::text_with(strings::TOO_LONG, &[("max", &max.to_string())]))
        });
    }
}
let submit = match multiline && props.enter_key == EnterKey::BreaksLine {
    true => None,
    false => props.on_submit.clone().or_else(|| {
        use_membership::<FormContext>().map(|form| Handler::from(move || form.submit()))
    }),
};
let counted_under = props.counter && !member.in_field();
if props.counter {
    member.ends_line_with(count.clone());
}
let required = member.required();
let caption_mark = member.caption_mark();
let caption_width = (placed == Placed::Captioned)
    .then(|| Reactive::of(move || TextInputTokens::current().width(size)));
let invalid = member.invalid();
let described = member.description();
let marked = {
    let tone = props.tone.clone();
    move || shared::toned(tone.as_ref())
};
let filling = shared::sheet::filling();
let preferred = {
    let filling = filling.clone();
    move |placed: bool| match placed && !filling() {
        true => SizeDimension::Px(TextInputTokens::current().width(size)),
        false => SizeDimension::Auto,
    }
};
let bounded = {
    let filling = filling.clone();
    move |placed: bool| match placed && !filling() {
        true => SizeDimension::Percent(1.0),
        false => SizeDimension::Auto,
    }
};
let floor = move |placed: bool| match placed && !filling() {
    true => SizeDimension::Px(0.0),
    false => SizeDimension::Auto,
};
let frame_width = (placed == Placed::Frame)
    .then(|| Reactive::of(move || TextInputTokens::current().width(size)));
let frame_lines = multiline.then(|| Reactive::of(move || lines_text.get()));

[view]
if counted_under
    col gap:(shared::gap_xs(size))
            width:(preferred(placed == Placed::Counted)) max_width:(bounded(placed == Placed::Counted)) min_width:(floor(placed == Placed::Counted))
        view captioned
        row justify:end align:start gap:(shared::gap_md(size))
            children count
else
    view captioned

[view "captioned"]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) track_note_id:label_note required:caption_mark preferred_width:caption_width focus:line
    view frame

[view "frame"]
input_frame size:size leading:(leading.clone()) trailing:(trailing.clone()) header:(header.clone()) footer:(footer.clone())
        focus:line lines:frame_lines reads:(kind.direction())
        disabled:(disabled()) invalid:(invalid()) preferred_width:frame_width style:props.style
    if multiline
        scroll min_height:(rows as f32 * $lines_text.line) max_height:(max_rows as f32 * $lines_text.line)
            input value:value lines:lines placeholder:(hint()) a11y_label:(name())
                    font_size:(size.text_scale())em accent:(marked()) min_height:(rows as f32 * $lines_text.line)
                    track_focus_id:line track_text:lines_text
                    on_submit:submit text_kind:kind autofill:autofill
                    on_key:(keys.clone().map(|hook| move |key: &Key, modifiers: ModifiersState| hook(key, modifiers)))
                    consumes_keys:(props.consumes_keys)
                    on_paste:(props.on_paste.clone().map(|hook| move |request: PasteRequest<'_>| hook(request)))
                    described:(described()) described_by:(label_note.get()) invalid:(invalid()) required:(required())
                    active_descendant:(props.active_descendant.as_ref().and_then(|read| read()))
                    controls:(props.controls.as_ref().and_then(|read| read()))
    else if props.secret
        input value:value lines:lines placeholder:(hint()) a11y_label:(name())
                font_size:(size.text_scale())em accent:(marked()) track_focus_id:line
                height:(shared::control_height(size)) grow:1 min_width:0
                on_submit:submit text_kind:kind autofill:autofill secret:(!$shown)
                on_key:(keys.clone().map(|hook| move |key: &Key, modifiers: ModifiersState| hook(key, modifiers)))
                consumes_keys:(props.consumes_keys)
                on_paste:(props.on_paste.clone().map(|hook| move |request: PasteRequest<'_>| hook(request)))
                described:(described()) described_by:(label_note.get()) invalid:(invalid()) required:(required())
                active_descendant:(props.active_descendant.as_ref().and_then(|read| read()))
                controls:(props.controls.as_ref().and_then(|read| read()))
    else
        input value:value lines:lines placeholder:(hint()) a11y_label:(name())
                font_size:(size.text_scale())em accent:(marked()) track_focus_id:line
                height:(shared::control_height(size)) grow:(if slotted { 1.0 } else { 0.0 }) min_width:(floor(slotted))
                on_submit:submit
                text_kind:kind autofill:autofill
                on_key:(keys.clone().map(|hook| move |key: &Key, modifiers: ModifiersState| hook(key, modifiers)))
                consumes_keys:(props.consumes_keys)
                on_paste:(props.on_paste.clone().map(|hook| move |request: PasteRequest<'_>| hook(request)))
                described:(described()) described_by:(label_note.get()) invalid:(invalid()) required:(required())
                active_descendant:(props.active_descendant.as_ref().and_then(|read| read()))
                controls:(props.controls.as_ref().and_then(|read| read()))
