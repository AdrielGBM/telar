[logic]
use crate::forms::field::context::FieldContext;
use crate::forms::field::error_lines::{ErrorLinesProps, error_lines};
use crate::shared;
use telar::{ControlSize, NodeId, SizeDimension};

/// The tokens of what a [`field`](crate::field) says under its control, which an application's theme supplies through a `#[theme(extension)]` field. A [`field_group`](crate::field_group) and a [`step`](crate::step) say what is wrong with them the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct FieldTokens {
    /// Leaves out the mark before each error, [`Mark::Danger`](crate::Mark::Danger) as the theme maps it, which tells an error from the description by more than its color. `None` draws it.
    #[token(or = || false)]
    pub error_mark_hidden: Option<bool>,
}

/// One control with what is said about it: a description under it, and the errors saying why what it holds is wrong.
///
/// The field never names its control: the control names itself, as a checkbox does with its `label`. It finds the field through a [`FieldMember`](crate::FieldMember) as it builds, and is described by the field's description and each error the field shows, announced invalid while it shows any and required while the field is, and drawn in the danger tone while invalid, each control in its own way: a checkbox draws its box's frame in it while off, a text input its whole frame. A control takes no `invalid` of its own, so invalid always comes with the reasons the errors give.
///
/// What is wrong is what the control finds itself, then what `error` says: inside a [`form`](crate::form), a required control that holds nothing says so in the locale's words ("Fill in this field."); anywhere, a text input past its `max_length` says that too. Inside a [`form`](crate::form), none of it shows until the person has left the field or tried to submit the form, so a field nobody has reached yet is not drawn wrong; outside one, it shows at once.
///
/// The description and the errors stand under the control, each error on a line of its own in the danger tone, after a mark a theme can leave out ([`FieldTokens`]), and announced as it appears, without taking focus. Under a control whose label sits beside it, as a checkbox's does, they line up with the label's words rather than with the box. What a control keeps under it of its own, as a text input's count of what was typed, ends their first line, and they wrap in the room it leaves them.
///
/// A control that takes a width of its own, as a text input does, hands it to the field: the field is then the box its call places, at that width where what holds it leaves the room and never wider than what holds it, and the control is as wide as the field.
pub struct Props {
    /// The control the field is about: one, which finds the field as it builds.
    #[props(default)]
    pub children: Children,
    /// Help drawn under the control in the quieter ink of a caption, and said to a reader after the control's name, role and state. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Each thing wrong with what the control holds now that the control cannot find itself, one message to each, as a format it does not know or a name already taken: drawn under the description, after what the control finds, a line each in the danger tone, and announced as it appears; said to a reader after the description, in order. One message is written as it is (`error:"Use a name no other preset has"`), and an `Option` of one is that message or none. Empty (the default) adds nothing to what the control finds.
    #[props(into, default)]
    pub error: Reactive<Vec<String>>,
    /// Whether the control must be filled in before what it belongs to is submitted: a reader is told so by the control, a control whose name is drawn marks it, as a checkbox does after its label and a text input after its caption, and inside a [`form`](crate::form) a control that holds nothing is wrong.
    #[props(into, default)]
    pub required: Reactive<bool>,
    /// How large the texts under the control are drawn, and the space between them and it: the size of the control the field wraps.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let node: RwSignal<Option<NodeId>> = signal(None);
let field = FieldContext::new(props.description, props.error, props.required, node);
let shown = move || field.shown_errors();
let width = {
    let filling = shared::sheet::filling();
    move || field.preferred_width().filter(|_| !filling())
};

[view]
col track_node_id:node width:(width()) max_width:(width().map(|_| SizeDimension::Percent(1.0)))
        min_width:(width().map(|_| 0.0))
    children props.children member_of:field
    // The texts stand in a row only beside what the control keeps at the line's end, so a field around any other control lays them out as one column.
    if let Some(end) = field.line_end()
        row pad_start:(field.label_start()) gap:(shared::gap_md(size)) align:start
            col grow:1 shrink:1 min_width:0 font_size:(size.text_scale() * shared::CAPTION_RATIO)em
                    color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
                if let Some(description) = $props.description
                    text "{$description}" margin_top:(shared::gap_xs(size))
                error_lines errors:(shown()) size:size
            col shrink:0 margin_top:(shared::gap_xs(size))
                children end
    else
        col pad_start:(field.label_start()) font_size:(size.text_scale() * shared::CAPTION_RATIO)em
                color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
            if let Some(description) = $props.description
                text "{$description}" margin_top:(shared::gap_xs(size))
            error_lines errors:(shown()) size:size
