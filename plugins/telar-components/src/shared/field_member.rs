//! [`FieldMember`]: how a control reads the [`field`](crate::field) and the [`field_group`](crate::field_group) it stands in.

use telar::{Children, Handler, Membership, Reactive, use_membership};

use crate::forms::field::context::{FieldContext, MissingValue, said_together};
use crate::forms::field_group::context::FieldGroupContext;
use crate::forms::form::context::FormContext;
use crate::strings;

/// What a control reads of the [`field`](crate::field) and the [`field_group`](crate::field_group) it stands in, found once with [`find`](Self::find) as it builds, and what it tells them: every control, first-party or a plugin's own, joins a field and a group through it alone.
///
/// - **Disabled.** A member of a group is [`disabled`](Self::disabled) while the group is, in addition to while it is itself, and a group inside a member of a disabled group is disabled with it. While the control is disabled its field shows no error and holds no form back.
/// - **Invalid, required, described.** While the field shows any error the control is [`invalid`](Self::invalid): announced so, and drawn in the danger tone in whatever way fits it, never taking an `invalid` of its own. While the field is [`required`](Self::required) it is announced required, and its caption carries the [`caption_mark`](Self::caption_mark). Its [`description`](Self::description) is the field's description and then each error the field shows, said after its name, role and state; a control made of several says it is required first in that description instead, its [`group_description`](Self::group_description). What it draws in the danger tone follows [`shows_invalid`](Self::shows_invalid), which also holds while the control it is a part of is invalid.
/// - **Checked.** A control says when it holds nothing with [`missing_when`](Self::missing_when), something begun and not finished with [`unfinished_when`](Self::unfinished_when), and what else its own limits refuse with [`rejects`](Self::rejects); the field turns each into the error it shows. It says what it holds with [`holds`](Self::holds), so an error that comes back once a [`form`](crate::form) was submitted shows while the control still holds what was sent.
/// - **Submitted.** Enter in a control typed on one line submits the [`form`](crate::form) around it with [`form_submit`](Self::form_submit), once what is typed is settled.
/// - **Laid out.** A control whose label sits beside it says where the label's words begin with [`label_starts_at`](Self::label_starts_at), one that takes a width of its own hands it over with [`prefers_width`](Self::prefers_width), and what it keeps under it goes to the end of the field's line with [`ends_line_with`](Self::ends_line_with). A caption beside the control says how far along the control stands with [`stands_after`](Self::stands_after), and lines up with every other caption of the group through [`lines_up_label`](Self::lines_up_label) and [`label_column`](Self::label_column).
/// - **Holding.** What the control holds in slots of its own, a button in its `trailing` or a tag after its caption, and the controls it is made of, are built through [`slot`](Self::slot), outside the field: the control takes what the field says once, for the whole of it, so no control there is announced invalid beside it or tells the field what it holds. The group around it still disables them. The controls whose look shows the whole is wrong, a color picker's swatches, are built through [`parts`](Self::parts) instead, the same way, and draw themselves in the danger tone while the control they make up is invalid.
///
/// Outside a field and a group it reads as a control standing alone: enabled unless it disables itself, never invalid or required, described by nothing, and what it tells goes nowhere. Content shown in an overlay is built where neither is in force, so a menu opened from the control holds no member of either.
#[derive(Clone, Copy)]
pub struct FieldMember {
    field: Option<FieldContext>,
    group: Option<FieldGroupContext>,
    whole: Option<WholeContext>,
    form: Option<FormContext>,
}

/// What a control made of several gives the controls it is built from through [`FieldMember::parts`]: whether it is invalid, which they draw and do not announce.
#[derive(Clone, Copy, Membership)]
struct WholeContext {
    invalid: Reactive<bool>,
}

impl FieldMember {
    /// The field and the group the control being built stands in, either or both absent.
    pub fn find() -> Self {
        Self {
            field: use_membership::<FieldContext>(),
            group: use_membership::<FieldGroupContext>(),
            whole: use_membership::<WholeContext>(),
            form: use_membership::<FormContext>(),
        }
    }

    /// Whether the control stands in a [`field`](crate::field), which then lays out what stands under it and takes the width it prefers.
    pub fn in_field(&self) -> bool {
        self.field.is_some()
    }

    /// Reads whether the control is disabled now: while `own` reads true, or while the group around it disables its members. The field around the control is told, and finds nothing wrong while it is. A control reads it before it builds what it is made of, since the first in the field to do so answers for it.
    pub fn disabled(&self, own: Reactive<bool>) -> impl Fn() -> bool + Copy + 'static {
        let group = self.group;
        let disabled = move || own.get() || group.is_some_and(|group| group.disabled());
        if let Some(field) = &self.field {
            field.disabled_while(disabled);
        }
        disabled
    }

    /// Reads whether what the control holds is wrong now: while the field around it shows any error.
    pub fn invalid(&self) -> impl Fn() -> bool + Copy + 'static {
        let field = self.field;
        move || field.is_some_and(|field| field.invalid())
    }

    /// Reads whether the control is drawn in the danger tone now: while it is [`invalid`](Self::invalid), and, built as one of the controls another is made of ([`parts`](Self::parts)), while that one is, which only that one announces.
    pub fn shows_invalid(&self) -> impl Fn() -> bool + Copy + 'static {
        let (invalid, whole) = (self.invalid(), self.whole);
        move || invalid() || whole.is_some_and(|whole| whole.invalid.get())
    }

    /// Reads whether the control must be filled in before what it belongs to is submitted: while the field around it is required.
    pub fn required(&self) -> impl Fn() -> bool + Copy + 'static {
        let field = self.field;
        move || field.is_some_and(|field| field.required())
    }

    /// Reads what a reader hears after the control's name, role and state: the field's description and each error it shows, or `None` while the field says none of them or there is no field.
    pub fn description(&self) -> impl Fn() -> Option<String> + Copy + 'static {
        let field = self.field;
        move || field.and_then(|field| field.description())
    }

    /// Reads what a reader hears after the name of a control made of several, a group of radios or of toggles: "Required" first while the field around it is required, since a group has no required state of its own to announce, then what [`description`](Self::description) reads.
    pub fn group_description(&self) -> impl Fn() -> Option<String> + Copy + 'static {
        let (required, described) = (self.required(), self.description());
        move || {
            said_together([
                required().then(|| strings::text(strings::REQUIRED)),
                described(),
            ])
        }
    }

    /// What the control hands [`captioned`](crate::captioned) as its `required`: inside a field, whether it is required now, which draws the mark after the caption; outside one, `None`, which keeps no room for it.
    pub fn caption_mark(&self) -> Option<Reactive<bool>> {
        self.field.is_some().then(|| Reactive::of(self.required()))
    }

    /// Submits the [`form`](crate::form) around the control, or `None` for one standing outside a form: what Enter runs in a control typed on one line, which leaves Enter to the caller where there is none to submit.
    pub fn form_submit(&self) -> Option<Handler> {
        self.form.map(|form| Handler::from(move || form.submit()))
    }

    /// Says what the control holds, read as it changes, with what is typed in it and is no value yet: an error that reaches the field, or the group, once the form around it was submitted shows as it arrives while this still reads what was sent, and otherwise waits for the person to leave the control or submit again. A control that never says it holds what was sent for good. Withdrawn when the control is cleaned up; nothing outside a form.
    pub fn holds<T: PartialEq + 'static>(&self, value: impl Fn() -> T + 'static) {
        let Some(form) = &self.form else {
            return;
        };
        let value = Handler::from(value);
        let field = self.field.iter().map(FieldContext::held);
        let groups = self
            .group
            .iter()
            .flat_map(FieldGroupContext::and_around)
            .map(|group| group.held());
        for held in field.chain(groups).chain([form.held()]) {
            held.hold(value);
        }
    }

    /// Says when the control holds nothing, read as it changes, and what holding nothing is for it: wrong while the field is required and stands in a [`form`](crate::form). Withdrawn when the control is cleaned up; nothing outside a field.
    pub fn missing_when(&self, kind: MissingValue, empty: impl Fn() -> bool + 'static) {
        if let Some(field) = &self.field {
            field.missing_when(kind, empty);
        }
    }

    /// Says what the control's own limits refuse in what it holds, read as it changes, or `None` while they refuse nothing: wrong whether the field is required or not. Withdrawn when the control is cleaned up; nothing outside a field.
    pub fn rejects(&self, refused: impl Fn() -> Option<String> + 'static) {
        if let Some(field) = &self.field {
            field.rejects(refused);
        }
    }

    /// Says what the control holds that is begun and not finished, read as it changes, or `None` while it is not: wrong while the field stands in a [`form`](crate::form). Withdrawn when the control is cleaned up; nothing outside a field.
    pub fn unfinished_when(&self, unfinished: impl Fn() -> Option<String> + 'static) {
        if let Some(field) = &self.field {
            field.unfinished_when(unfinished);
        }
    }

    /// Says where the words of the control's label begin along the line from its start edge, read as it changes, so the field's texts line up with them rather than with the control's box. Withdrawn when the control is cleaned up; nothing outside a field.
    pub fn label_starts_at(&self, start: impl Fn() -> f32 + 'static) {
        if let Some(field) = &self.field {
            field.label_starts_at(start);
        }
    }

    /// Says the width the control takes where what holds it leaves the room, read as it changes, which the field takes in its stead, the control then as wide as the field. Withdrawn when the control is cleaned up; nothing outside a field.
    pub fn prefers_width(&self, width: impl Fn() -> f32 + 'static) {
        if let Some(field) = &self.field {
            field.prefers_width(width);
        }
    }

    /// Hands the field what the control keeps at the end of the line under it, which the field builds beside its description and errors. Withdrawn when the control is cleaned up; nothing outside a field.
    pub fn ends_line_with(&self, end: Children) {
        if let Some(field) = &self.field {
            field.ends_line_with(end);
        }
    }

    /// Says the control stands `room` along from the field's start edge, past a caption beside it, read as it changes: the field's texts begin there, and the field is that much wider than the width the control prefers. Withdrawn when the caption is cleaned up; nothing outside a field.
    pub fn stands_after(&self, room: impl Fn() -> f32 + 'static) {
        if let Some(field) = &self.field {
            field.stands_after(room);
        }
    }

    /// Says the width a caption beside its control takes on its own, read as it changes, so the controls of the group, and of every group in the same [`LabelColumn`](crate::LabelColumn), stand in one column. Withdrawn when the caption is cleaned up; nothing outside a group.
    pub fn lines_up_label(&self, width: impl Fn() -> f32 + 'static) {
        if let Some(group) = &self.group {
            group.labels().lines_up(width);
        }
    }

    /// Reads the width every caption beside its control in the group's column takes, the widest of them on its own, or `0` outside a group.
    pub fn label_column(&self) -> impl Fn() -> f32 + Copy + 'static {
        let group = self.group;
        move || group.map_or(0.0, |group| group.labels().width())
    }

    /// What the control holds in `content`, one of its own slots or the controls it is made of, built where the field around it is not in force: the control takes what the field says once, for the whole of it, so a color picker's hex field is not announced invalid beside the picker, and a checkbox in a text input's `footer` tells the field nothing of what it holds. The group around it still disables them. The same recipe outside a field.
    pub fn slot(content: &Children) -> Children {
        content
            .without_membership::<FieldContext>()
            .without_membership::<WholeContext>()
    }

    /// The controls the control is made of, a color picker's swatches among them, built as [`slot`](Self::slot) builds them, and drawn in the danger tone while the control is [`invalid`](Self::invalid), which they read through [`shows_invalid`](Self::shows_invalid).
    pub fn parts(&self, content: &Children) -> Children {
        let content = content.without_membership::<FieldContext>();
        let whole = WholeContext {
            invalid: Reactive::of(self.invalid()),
        };
        Children::new(move || content.build_with_membership(whole))
    }
}

#[cfg(test)]
#[path = "field_member.test.rs"]
mod tests;
