[logic]
use crate::inputs::field::context::FieldContext;
use crate::shared;
use telar::ControlSize;

/// One control with what is said about it: a description under it, and the errors saying why what it holds is wrong.
///
/// The field never names its control: the control names itself, as a checkbox does with its `label`. It finds the field through a [`FieldContext`] as it builds, and is described by the field's description and each of its errors, announced invalid while there is any error and required while the field is, and drawn in the danger tone while invalid, each control in its own way: a checkbox draws its box's frame in it while off. A control takes no `invalid` of its own, so invalid always comes with the reasons the errors give.
///
/// The description and the errors stand under the control, each error on a line of its own in the danger tone and announced as it appears, without taking focus. Under a control whose label sits beside it, as a checkbox's does, they line up with the label's words rather than with the box.
pub struct Props {
    /// The control the field is about: one, which finds the field as it builds.
    #[props(default)]
    pub children: Children,
    /// Help drawn under the control in the quieter ink of a caption, and said to a reader after the control's name, role and state. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Each thing wrong with what the control holds now, one message to each: drawn under the description, a line each in the danger tone, and announced as it appears; said to a reader after the description, in order; and making the control invalid while there is any. One message is written as it is (`error:"Accept the license"`), and an `Option` of one is that message or none. Empty (the default) is a control with nothing wrong.
    #[props(into, default)]
    pub error: Reactive<Vec<String>>,
    /// Whether the control must be filled in before what it belongs to is submitted: a reader is told so by the control.
    #[props(into, default)]
    pub required: Reactive<bool>,
    /// How large the texts under the control are drawn, and the space between them and it: the size of the control the field wraps.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let field = FieldContext::new(
    props.description.clone(),
    props.error.clone(),
    props.required.clone(),
);

[view]
col
    children props.children member_of:field
    col pad_start:(field.label_start()) font_size:(size.text_scale() * shared::CAPTION_RATIO)em
            color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
        if let Some(description) = $props.description
            text "{description}" margin_top:(shared::gap_xs(size))
        // Always present, so a reader already follows it when an error arrives in it.
        col role:status
            for error in $props.error
                text "{$error}" margin_top:(shared::gap_xs(size)) color:(shared::error_ink())
