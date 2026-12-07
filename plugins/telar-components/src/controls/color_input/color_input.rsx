[logic]
use std::rc::Rc;

use crate::controls::color_picker::color_picker::{chip, hex_of};
use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::shared;
use crate::shared::trigger::TriggerContext;
use crate::{
    ColorPickerProps, InputFrameProps, LabelPlacement, PopoverProps, TextInputTokens,
    color_picker, input_frame, popover,
};
use telar::{
    AlignItems, Clip, ClippedItem, NamedKey, StyledContainer, Text, TextWrap, use_membership,
};

/// A field that shows a color and opens a [`color_picker`](crate::color_picker) to change it: a framed box, as a [`text_input`](crate::text_input)'s, holding a chip of the color and its hex, and the picker in a [`popover`](crate::popover) under it while it is open. For a form, where a whole picker standing open would take the room of every field around it.
///
/// A reader calls it by its `label` and hears the color's hex as its value. A press, Enter, Space or Down opens the picker, which takes the keyboard; Escape or a press away closes it, and the keyboard comes back to the field. Every change the picker makes is the field's at once.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
    /// The bound color. `None` (the default) is uncontrolled, starting at the theme accent.
    #[props(some, into, default)]
    pub value: Option<RwSignal<Color>>,
    /// Offers the picker's opacity slider, and shows the color's alpha in its hex while it is not opaque. On by default.
    #[props(default = true)]
    pub alpha: bool,
    /// A small caption stacked above the frame, and what a reader calls the field and the picker it opens.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the frames line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line. Not part of the name a reader calls the field by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the field and its picker are drawn: the frame's height, padding, text and chip, the caption, and the picker, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the color every change the picker makes.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Color)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The swatches the picker offers: [`toggle_item`](crate::toggle_item)s whose value is a `Color`, as a [`color_picker`](crate::color_picker)'s children are.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let alpha = props.alpha;
let value = props.value.unwrap_or_else(|| signal(shared::accent()));
let open = signal(false);
let note: RwSignal<Option<telar::NodeId>> = signal(None);
let field = use_membership::<FieldContext>();
let group_of = use_membership::<FieldGroupContext>();
let unavailable = {
    let (own, group_of) = (props.disabled.clone(), group_of.clone());
    move || own.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled)
};
let invalid = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::invalid)
};
let described = {
    let field = field.clone();
    move || field.as_ref().and_then(FieldContext::description)
};
let required = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::required)
};
if let Some(field) = &field {
    field.prefers_width(move || TextInputTokens::current().width(size));
}
let has_caption = !props.label_hidden && shared::is_captioned(&props.label);
let preferred = || Reactive::of(move || TextInputTokens::current().width(size));
let caption_width = (field.is_none() && has_caption).then(preferred);
let frame_width = (field.is_none() && !has_caption).then(preferred);
let caption_mark = field.is_some().then(|| Reactive::of(required.clone()));
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};

let frame = {
    let (label, style, unavailable, invalid) = (
        props.label.clone(),
        props.style.clone(),
        unavailable.clone(),
        invalid.clone(),
    );
    Children::one(move || {
        let hex = Text::declaring(
            move || hex_of(value.get(), alpha),
            LayoutStyle::new().min_width(0.0),
            move |text| shared::control_text(size, text, 1.0).with_text_wrap(TextWrap::NoWrap),
        )?;
        let face_box = move || {
            LayoutStyle::row()
                .align_items(AlignItems::CENTER)
                .min_height(shared::control_height(size))
                .flex_grow(1.0)
                .min_width(0.0)
        };
        let named = label.clone();
        let face = StyledContainer::new(
            face_box(),
            |_r| RectStyle::default(),
            children![ClippedItem::new(box_item(hex), Clip::x())],
        )?
        .styled_by(face_box)
        .on_press(move || open.update(|shown| *shown = !*shown))
        .on_any_key(move |key: &Key| {
            let held = telar::modifiers();
            let opens = matches!(key, Key::Named(NamedKey::ArrowDown))
                && (held.is_plain() || held == shared::ALT);
            if opens {
                open.set(true);
            }
            opens
        })
        .stop(Role::ComboBox)
        .ringed_by_frame(|| true);
        let face = telar::Accessible::a11y_label(face, move || named.get())
            .valued(move || Some(telar::Value::Text(hex_of(value.get(), alpha).into())))
            .disabled(unavailable.clone())
            .described_by(move || note.get())
            .described(described.clone())
            .invalid(invalid.clone())
            .required(required.clone());
        let focus = signal(face.focus_id());
        if let Some(opener) = use_membership::<TriggerContext>() {
            opener.claim(focus);
        }
        let face = std::cell::Cell::new(Some(box_item(face)));
        input_frame(
            InputFrameProps::props()
                .size(size)
                .focus(focus)
                .disabled(Reactive::of(unavailable.clone()))
                .invalid(Reactive::of(invalid.clone()))
                .maybe_preferred_width(frame_width.clone())
                .maybe_style(style.clone())
                .leading(Children::one(move || {
                    chip(size, value, shared::icon_size(size))
                }))
                .children(Children::one(move || {
                    Ok(face.take().expect("a color input's face is placed once"))
                }))
                .trailing(Children::one(move || {
                    shared::mark(
                        size,
                        || shared::Mark::ChevronDown,
                        |text| text.color.faded(shared::QUIET_ALPHA),
                    )
                }))
                .build(),
        )
    })
};
let picker = {
    let (label, swatches, on_change) = (
        props.label.clone(),
        props.children.clone(),
        props.on_change.clone(),
    );
    Children::one(move || {
        color_picker(
            ColorPickerProps::props()
                .value(value)
                .alpha(alpha)
                .size(size)
                .label(label.clone())
                .label_hidden(true)
                .maybe_on_change(on_change.clone())
                .children(swatches.clone())
                .build(),
        )
    })
};
let control = Children::one({
    let label = props.label.clone();
    move || {
        popover(
            PopoverProps::props()
                .control(open)
                .label(label.clone())
                .size(size)
                .trigger(frame.clone())
                .children(picker.clone())
                .build(),
        )
    }
});

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) note_id:note required:caption_mark preferred_width:caption_width
    children control
