//! [`FieldContext`]: the membership a [`field`](crate::field) gives the control it wraps, through which the control reads what the field says of it and tells the field how to lay out what stands under it.

use telar::{Children, Membership, Reactive, RwSignal, on_cleanup, signal};

/// The membership a [`field`](crate::field) gives the control it wraps: what describes the control, whether it is invalid or required, and how the line under it is laid out.
///
/// A control finds it with [`use_membership`](telar::use_membership) as it builds and decides for itself how each part shows:
///
/// - **Described.** [`description`](Self::description) is what a reader hears after the control's name, role and state: the field's description, then each of its errors.
/// - **Invalid.** While the field has any error, the control is [`invalid`](Self::invalid): announced so, and drawn in the danger tone where it draws a frame, as a checkbox's box is while off. Invalid always comes with the reasons the errors give.
/// - **Required.** While the field is [`required`](Self::required), the control is announced required.
/// - **Aligned.** A control whose label sits beside it on one line, as a checkbox's does, says where those words begin with [`label_starts_at`](Self::label_starts_at), so the texts under it line up with the label rather than with the box. A control that says nothing has them under its own start edge.
/// - **Sized.** A control that takes a width of its own where what holds it leaves the room, as a text input does, hands that width to the field with [`prefers_width`](Self::prefers_width): the field is then the box its call places, at that width, and the control takes the field's width, so the line under it ends where the control does. A control that says nothing is as wide as it is, in a field as wide as what holds the field makes it. A label beside the control, as a text input may draw, says how far along the control stands with [`stands_after`](Self::stands_after): the field is that much wider, and its texts begin there.
/// - **Ending the line.** A control that keeps something of its own under it, as a text input keeps the count of what was typed, hands it to the field with [`ends_line_with`](Self::ends_line_with): the field builds it at the end of the line under the control, beside its description and errors, which wrap in the room it leaves them. Neither is measured to place the other: the line is a row in which the texts grow and what ends it keeps its own width.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from the control holds nothing the field describes.
#[derive(Clone)]
pub struct FieldContext {
    description: Reactive<Option<String>>,
    error: Reactive<Vec<String>>,
    required: Reactive<bool>,
    label_start: RwSignal<Option<Reactive<f32>>>,
    after: RwSignal<Option<Reactive<f32>>>,
    width: RwSignal<Option<Reactive<f32>>>,
    line_end: RwSignal<Option<Children>>,
}

impl Membership for FieldContext {}

impl FieldContext {
    /// The membership for a field that says `description` of its control, every message of `error` saying what is wrong with what the control holds, and whether the control is `required`, each read as it changes.
    pub fn new(
        description: Reactive<Option<String>>,
        error: Reactive<Vec<String>>,
        required: Reactive<bool>,
    ) -> Self {
        Self {
            description,
            error,
            required,
            label_start: signal(None),
            after: signal(None),
            width: signal(None),
            line_end: signal(None),
        }
    }

    /// The membership a control made of other controls gives its own parts, shadowing the field around it: the control takes what the field says once, for the whole of it, and none of its parts takes any of it, so a color picker's hex field is not announced invalid beside the picker.
    pub(crate) fn silent() -> Self {
        Self::new(
            Reactive::Const(None),
            Reactive::Const(Vec::new()),
            Reactive::Const(false),
        )
    }

    /// What a reader hears after the control's name, role and state: the field's description and each of its errors, in the order they are drawn, or `None` while the field says none of them.
    pub fn description(&self) -> Option<String> {
        said_together(
            std::iter::once(self.description.get()).chain(self.error.get().into_iter().map(Some)),
        )
    }

    /// Whether what the control holds is wrong now: while the field has any error.
    pub fn invalid(&self) -> bool {
        !self.error.get().is_empty()
    }

    /// Whether the control must be filled in before what it belongs to is submitted.
    pub fn required(&self) -> bool {
        self.required.get()
    }

    /// Says where the words of the control's label begin, along the line from the control's start edge, read as it changes: past a checkbox's box and the gap after it. Said by a control being built, and withdrawn when that control is cleaned up.
    pub fn label_starts_at(&self, start: impl Fn() -> f32 + 'static) {
        self.label_start.set(Some(Reactive::of(start)));
        let label_start = self.label_start;
        on_cleanup(move || label_start.set(None));
    }

    /// Says the control stands `room` along from the field's start edge, read as it changes, past a label beside it: the texts under it begin there, and the field is that much wider than the width the control prefers. Said by what draws the label, and withdrawn when it is cleaned up.
    pub fn stands_after(&self, room: impl Fn() -> f32 + 'static) {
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
    pub fn prefers_width(&self, width: impl Fn() -> f32 + 'static) {
        self.width.set(Some(Reactive::of(width)));
        let held = self.width;
        on_cleanup(move || held.set(None));
    }

    /// The width the field takes where what holds it leaves the room: the one its control prefers, or `None` for a control that said none.
    pub fn preferred_width(&self) -> Option<f32> {
        self.width.get().map(|width| width.get() + self.after())
    }

    /// Hands the field what the control keeps at the end of the line under it, which the field builds there. Said by a control being built, and withdrawn when that control is cleaned up.
    pub fn ends_line_with(&self, end: Children) {
        self.line_end.set(Some(end));
        let held = self.line_end;
        on_cleanup(move || held.set(None));
    }

    /// What the control keeps at the end of the line under it, or `None` for a control that keeps nothing there.
    pub fn line_end(&self) -> Option<Children> {
        self.line_end.get()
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
