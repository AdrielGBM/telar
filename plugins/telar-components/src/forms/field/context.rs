//! [`FieldContext`]: the membership a [`field`](crate::field) gives the control it wraps, through which the control reads what the field says of it and tells the field where its label's words begin.

use telar::{Membership, Reactive, RwSignal, on_cleanup, signal};

/// The membership a [`field`](crate::field) gives the control it wraps: what describes the control, whether it is invalid or required, and where the words under it line up.
///
/// A control finds it with [`use_membership`](telar::use_membership) as it builds and decides for itself how each part shows:
///
/// - **Described.** [`description`](Self::description) is what a reader hears after the control's name, role and state: the field's description, then each of its errors.
/// - **Invalid.** While the field has any error, the control is [`invalid`](Self::invalid): announced so, and drawn in the danger tone where it draws a frame, as a checkbox's box is while off. Invalid always comes with the reasons the errors give.
/// - **Required.** While the field is [`required`](Self::required), the control is announced required.
/// - **Aligned.** A control whose label sits beside it on one line, as a checkbox's does, says where those words begin with [`label_starts_at`](Self::label_starts_at), so the texts under it line up with the label rather than with the box. A control that says nothing has them under its own start edge.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from the control holds nothing the field describes.
#[derive(Clone)]
pub struct FieldContext {
    description: Reactive<Option<String>>,
    error: Reactive<Vec<String>>,
    required: Reactive<bool>,
    label_start: RwSignal<Option<Reactive<f32>>>,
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
        }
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

    /// Where the texts under the control begin from its start edge: where its label's words do, or `0` for a control that said nothing.
    pub fn label_start(&self) -> f32 {
        self.label_start.get().map_or(0.0, |start| start.get())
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
