[logic]
use crate::forms::form::context::FormContext;

/// Fields and controls sent together: what it holds is submitted as one, and only while nothing in it is wrong.
///
/// A `button` with `submit` inside it submits it on a press, and so does Enter in a control typed on one line inside it: a text input with no `on_submit` of its own, and a number, code, date, time or color input or a combobox, which first settles what was typed. Submitting runs [`on_submit`](Self::on_submit) while no [`field`](crate::field) or [`field_group`](crate::field_group) inside it has anything wrong, what each control finds itself (a required one holding nothing, a text input past its `max_length`) and what each `error` says. While anything is wrong, it runs nothing: every error shows, and focus moves to the first control in Tab order whose field or group is wrong, which a reader then hears with its errors.
///
/// What is wrong with a field or a group shows once the person has left it, or once they tried to submit the form; a field nobody has reached yet is not drawn wrong. A submit that ran starts the form over, so a form the caller empties for the next entry shows nothing wrong until the person leaves a field or tries again. An error only the work behind `on_submit` can find, as a name already taken, is the caller's to hand back to its field's `error`, where it shows as it arrives, during `on_submit` or later, while the field still holds what was sent; once that changed, it waits for the person to leave the field or try again, as any other does.
///
/// A reader hears it as a form named by its `label`, a landmark to move to; on the web it is a `<form>`. It draws nothing of its own: what it holds stands one under the other, the theme's large step apart, as groups of controls stand, and where its call places it is written on the call.
///
/// Its fields, groups and controls find it through a [`FormContext`] as they build.
pub struct Props {
    /// What the form is called: its name to assistive technology, never drawn, since a heading over it says it to everyone else.
    #[props(into)]
    pub label: Reactive<String>,
    /// The fields, groups and controls the form holds, and the button that submits it.
    #[props(default)]
    pub children: Children,
    /// Runs when the form is submitted with nothing wrong in it.
    #[props(some, default)]
    pub on_submit: Option<Handler>,
}

let form = FormContext::new(props.on_submit);

[view]
col role:form a11y_label:$props.label gap:$theme.spacing_lg
    children props.children member_of:form
