//! [`FieldContext`]: the membership a [`field`](crate::field) gives the control it wraps, which the control reads and tells through a [`FieldMember`](crate::FieldMember), and the field reads to draw what stands under it.

use telar::{Children, Membership, NodeId, Reactive, RwSignal, on_cleanup, signal, use_membership};

use crate::forms::form::context::{ErrorsShown, FormContext, HeldValues};
use crate::shared::claims::Claims;
use crate::strings;

/// The membership a [`field`](crate::field) gives the control it wraps: what describes the control, whether it is invalid or required, and how the line under it is laid out.
///
/// A control reads it through a [`FieldMember`](crate::FieldMember) as it builds, and decides for itself how each part shows:
///
/// - **Described.** [`description`](crate::FieldMember::description) is what a reader hears after the control's name, role and state: the field's description, then each of its errors.
/// - **Checked.** What is wrong with the control is what the control finds itself, then what the field's `error` says. A control says when it holds nothing with [`missing_when`](crate::FieldMember::missing_when), which is wrong while the field is required and stands in a [`form`](crate::form), when it holds something unfinished with [`unfinished_when`](crate::FieldMember::unfinished_when), wrong in a form too, and what else its own limits refuse with [`rejects`](crate::FieldMember::rejects), as a text input past its `max_length` does.
/// - **Disabled.** While the control is [`disabled`](crate::FieldMember::disabled) nothing is wrong with it: the person cannot act on it, so its field shows no error and holds no [`form`](crate::form) back.
/// - **Shown.** What is wrong shows at once, unless the field stands in a [`form`](crate::form): there it shows once the person has left the field or tried to submit the form, and until then the field shows nothing wrong, but for an error that arrives after the form was submitted while the control still [`holds`](crate::FieldMember::holds) what was sent.
/// - **Invalid.** While the field shows any error, the control is [`invalid`](crate::FieldMember::invalid): announced so, and drawn in the danger tone where it draws a frame, as a checkbox's box is while off. Invalid always comes with the reasons the errors give.
/// - **Required.** While the field is [`required`](crate::FieldMember::required), the control is announced required.
/// - **Aligned.** A control whose label sits beside it on one line, as a checkbox's does, says where those words begin with [`label_starts_at`](crate::FieldMember::label_starts_at), so the texts under it line up with the label rather than with the box. A control that says nothing has them under its own start edge.
/// - **Sized.** A control that takes a width of its own where what holds it leaves the room, as a text input does, hands that width to the field with [`prefers_width`](crate::FieldMember::prefers_width): the field is then the box its call places, at that width, and the control takes the field's width, so the line under it ends where the control does. A control that says nothing is as wide as it is, in a field as wide as what holds the field makes it. A label beside the control, as a text input may draw, says how far along the control stands with [`stands_after`](crate::FieldMember::stands_after): the field is that much wider, and its texts begin there.
/// - **Ending the line.** A control that keeps something of its own under it, as a text input keeps the count of what was typed, hands it to the field with [`ends_line_with`](crate::FieldMember::ends_line_with): the field builds it at the end of the line under the control, beside its description and errors, which wrap in the room it leaves them. Neither is measured to place the other: the line is a row in which the texts grow and what ends it keeps its own width.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from the control holds nothing the field describes.
#[derive(Clone, Copy, Membership)]
pub struct FieldContext {
    description: Reactive<Option<String>>,
    error: Reactive<Vec<String>>,
    required: Reactive<bool>,
    disabled: Claims<Reactive<bool>>,
    missing: RwSignal<Option<(MissingValue, Reactive<bool>)>>,
    rejected: RwSignal<Option<Reactive<Option<String>>>>,
    unfinished: RwSignal<Option<Reactive<Option<String>>>>,
    held: HeldValues,
    in_form: bool,
    shown: Option<ErrorsShown>,
    label_start: RwSignal<Option<Reactive<f32>>>,
    after: RwSignal<Option<Reactive<f32>>>,
    width: RwSignal<Option<Reactive<f32>>>,
    line_end: RwSignal<Option<Children>>,
}

impl FieldContext {
    /// The membership for a field standing in the box `node` names, that says `description` of its control, every message of `error` saying what is wrong with what the control holds, and whether the control is `required`, each read as it changes. It enrolls with the [`form`](crate::form) around it, if any, until it is cleaned up.
    pub fn new(
        description: Reactive<Option<String>>,
        error: Reactive<Vec<String>>,
        required: Reactive<bool>,
        node: RwSignal<Option<NodeId>>,
    ) -> Self {
        let mut field = Self {
            description,
            error,
            required,
            disabled: Claims::new(),
            missing: signal(None),
            rejected: signal(None),
            unfinished: signal(None),
            held: HeldValues::new(),
            in_form: use_membership::<FormContext>().is_some(),
            shown: None,
            label_start: signal(None),
            after: signal(None),
            width: signal(None),
            line_end: signal(None),
        };
        let wrong = field;
        field.shown = Some(ErrorsShown::follow(node, field.held, move || {
            !wrong.errors().is_empty()
        }));
        field
    }

    /// Says when the control is disabled, read as it changes. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn disabled_while(&self, disabled: impl Fn() -> bool + 'static) {
        self.disabled.claim(Reactive::of(disabled));
    }

    /// Whether the control is disabled now. A control speaks before what it is made of, so the first to have spoken is the control itself, whatever a button inside it says of its own.
    fn control_disabled(&self) -> bool {
        self.disabled
            .with(|said| said.first().is_some_and(|(_, disabled)| disabled.get()))
    }

    /// Says when the control holds nothing, read as it changes, and what holding nothing is for it: wrong while the field is required and stands in a [`form`](crate::form), which is what a required control is filled in for. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn missing_when(&self, kind: MissingValue, empty: impl Fn() -> bool + 'static) {
        self.missing.set(Some((kind, Reactive::of(empty))));
        let held = self.missing;
        on_cleanup(move || held.set(None));
    }

    /// Says what the control's own limits refuse in what it holds, read as it changes, or `None` while they refuse nothing: wrong whether the field is required or not. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn rejects(&self, refused: impl Fn() -> Option<String> + 'static) {
        self.rejected.set(Some(Reactive::of(refused)));
        let held = self.rejected;
        on_cleanup(move || held.set(None));
    }

    /// Says what the control holds that is begun and not finished, read as it changes, or `None` while it is not, as a code with cells left to fill: wrong whether the field is required or not, while the field stands in a [`form`](crate::form), which would submit it half done. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn unfinished_when(&self, unfinished: impl Fn() -> Option<String> + 'static) {
        self.unfinished.set(Some(Reactive::of(unfinished)));
        let held = self.unfinished;
        on_cleanup(move || held.set(None));
    }

    /// What the control holds, told by the control as it is built.
    pub(crate) fn held(&self) -> HeldValues {
        self.held
    }

    /// Everything wrong with what the control holds now, shown or not: inside a form, that it holds nothing while required or holds something unfinished; anywhere, what its own limits refuse; then the field's `error`. Nothing while the control is disabled.
    pub fn errors(&self) -> Vec<String> {
        if self.control_disabled() {
            return Vec::new();
        }
        let missing = self.missing.get().and_then(|(kind, empty)| {
            (self.in_form && self.required.get() && empty.get())
                .then(|| strings::text(kind.message()))
        });
        let unfinished = self
            .unfinished
            .get()
            .filter(|_| self.in_form)
            .and_then(|unfinished| unfinished.get());
        let rejected = self.rejected.get().and_then(|refused| refused.get());
        missing
            .into_iter()
            .chain(unfinished)
            .chain(rejected)
            .chain(self.error.get())
            .collect()
    }

    /// What is wrong with what the control holds that shows now: every error, unless the field stands in a form the person has not tried to submit yet and they have not left the field, which shows none until what they sent is refused.
    pub fn shown_errors(&self) -> Vec<String> {
        match self.shown.as_ref().is_some_and(ErrorsShown::get) {
            true => self.errors(),
            false => Vec::new(),
        }
    }

    /// What a reader hears after the control's name, role and state: the field's description and each error it shows, in the order they are drawn, or `None` while the field says none of them.
    pub(crate) fn description(&self) -> Option<String> {
        said_together(
            std::iter::once(self.description.get())
                .chain(self.shown_errors().into_iter().map(Some)),
        )
    }

    /// Whether what the control holds is wrong now: while the field shows any error.
    pub(crate) fn invalid(&self) -> bool {
        !self.shown_errors().is_empty()
    }

    /// Whether the control must be filled in before what it belongs to is submitted.
    pub(crate) fn required(&self) -> bool {
        self.required.get()
    }

    /// Says where the words of the control's label begin, along the line from the control's start edge, read as it changes: past a checkbox's box and the gap after it. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn label_starts_at(&self, start: impl Fn() -> f32 + 'static) {
        self.label_start.set(Some(Reactive::of(start)));
        let label_start = self.label_start;
        on_cleanup(move || label_start.set(None));
    }

    /// Says the control stands `room` along from the field's start edge, read as it changes, past a label beside it: the texts under it begin there, and the field is that much wider than the width the control prefers. Said by what draws the label, and withdrawn when it is cleaned up.
    pub(crate) fn stands_after(&self, room: impl Fn() -> f32 + 'static) {
        self.after.set(Some(Reactive::of(room)));
        let after = self.after;
        on_cleanup(move || after.set(None));
    }

    fn after(&self) -> f32 {
        self.after.get().map_or(0.0, |room| room.get())
    }

    /// Where the texts under the control begin from the field's start edge: past a label beside the control, then where the control's own label's words do, or `0` for a control that said nothing.
    pub fn label_start(&self) -> f32 {
        self.after() + self.label_start.get().map_or(0.0, |start| start.get())
    }

    /// Says the width the control takes where what holds it leaves the room, read as it changes, which the field then takes in its stead. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn prefers_width(&self, width: impl Fn() -> f32 + 'static) {
        self.width.set(Some(Reactive::of(width)));
        let held = self.width;
        on_cleanup(move || held.set(None));
    }

    /// The width the field takes where what holds it leaves the room: the one its control prefers, or `None` for a control that said none.
    pub fn preferred_width(&self) -> Option<f32> {
        self.width.get().map(|width| width.get() + self.after())
    }

    /// Hands the field what the control keeps at the end of the line under it, which the field builds there. Said by a control being built, and withdrawn when that control is cleaned up.
    pub(crate) fn ends_line_with(&self, end: Children) {
        self.line_end.set(Some(end));
        let held = self.line_end;
        on_cleanup(move || held.set(None));
    }

    /// What the control keeps at the end of the line under it, or `None` for a control that keeps nothing there.
    pub fn line_end(&self) -> Option<Children> {
        self.line_end.get()
    }
}

/// What a control holds when it holds nothing, which names what a required field asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingValue {
    /// Text to type, as a text input's.
    Text,
    /// A box to check, as a checkbox's.
    Check,
    /// An option to choose, as a select's, a combobox's, a radio group's or a toggle group's.
    Choice,
    /// A file to pick, as a file input's.
    File,
    /// A date to pick or type, as a date picker's or a date input's.
    Date,
    /// A shortcut to press, as a key recorder's.
    Shortcut,
}

impl MissingValue {
    fn message(self) -> &'static str {
        match self {
            Self::Text => strings::FILL_IN,
            Self::Check => strings::CHECK_TO_CONTINUE,
            Self::Choice => strings::CHOOSE_ONE,
            Self::File => strings::CHOOSE_A_FILE,
            Self::Date => strings::CHOOSE_A_DATE,
            Self::Shortcut => strings::PRESS_A_SHORTCUT,
        }
    }
}

/// The texts that describe a control or a group read one after the other, those that say something in the order given: separated by a space, as the texts a description is made of are. `None` while none says anything.
pub(crate) fn said_together(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let said: Vec<String> = parts.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(" "))
}

#[cfg(test)]
#[path = "context.test.rs"]
mod tests;
