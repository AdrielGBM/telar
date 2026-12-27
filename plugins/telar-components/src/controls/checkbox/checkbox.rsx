[logic]
use crate::LabelPlacement;
use crate::controls::checkbox::checkbox_box::{CheckboxBoxProps, checkbox_box};
use crate::controls::control_label::control_label::{ControlLabelProps, control_label};
use crate::forms::control_card::context::ControlCardContext;
use crate::forms::field::context::{MissingValue, said_together};
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::FramedContext;
use crate::shared;
use crate::shared::field_member::FieldMember;
use telar::{Binding, ControlSize, Handler, Toggled, Tone, use_membership};

/// A checkbox's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the checkbox paints, so a theme that moves the role still moves every checkbox it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CheckboxTokens {
    /// Side of the box at the regular size, scaled with the checkbox's own. `None` is [`metrics::icon_size`](crate::metrics::icon_size).
    #[token(or = shared::icon_size, scaled)]
    pub size: Option<f32>,
    /// Corner radius of the box at the regular size, scaled with the checkbox's own so the box keeps its shape. `None` is the theme's `radius_item`.
    #[token(or = |size| shared::radius_item() * size.scale(), scaled)]
    pub radius: Option<f32>,
    /// Width of the box's frame. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub border_width: Option<f32>,
}

/// A box and the words that name it, which a press on either turns on or off: by pointer, by Space or Enter, or by a reader.
///
/// Off, the box is the surface in the theme's control frame; on, it is filled in its tone and marked in an ink worked out to read on that fill. While `indeterminate`, it stands for a set of which only some are on: filled as when on, and announced as mixed.
///
/// The box and its words are one control, so a press on the label or on the description under it toggles it too, and the focus ring goes round all of them. With `label_hidden` the box is drawn alone, the label still its name and the description still what describes it.
///
/// Inside a [`field`](crate::field), it is described by its own description, then the field's description and error, announced invalid while there is an error and required while the field is, with the required mark after its label unless the label is hidden, and its box's frame is drawn in the danger tone while off and invalid; the field's texts line up with its label. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
///
/// In the `action` of a list's or a tree's row it is a cell of the grid the rows make, reached with the grid's arrows rather than Tab and ticked by its Enter or Space ([`PartMember`](crate::PartMember)).
///
/// Set at the edge of a framed box ([`FramedContext`]), its box is rounded concentric with the frame.
#[props(former(checked = selected, color = tone))]
pub struct Props {
    /// What the checkbox is called: the words drawn beside the box, and its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the label undrawn while it stays the name a reader hears, for a control whose meaning the place around it already shows: a table row's "Select Frame 1", the "Select all" over a column. The box alone is then the visible control, its pointer target grown to the smallest one. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Where the label stands as a caption, muted and at a caption's share of the text as a [`text_input`](crate::text_input)'s is: above the box or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), it takes the width of the group's widest such caption, so the box stands in one column with the other controls, and a description goes under the box. `None` (the default) draws the label after the box as the words of the control.
    #[props(some, default)]
    pub label_placement: Option<LabelPlacement>,
    /// What the checkbox says of its choice: drawn under the label, or under the box where the label is a caption, in the quieter ink of a caption, wrapping in the room the row leaves it, and what a reader hears it described by, before what a [`control_card`](crate::control_card) or a [`field`](crate::field) around it says. While the label is hidden it is not drawn and still heard. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Binds the checkbox to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press flips: its box filled and marked while on. `None` (the default) is a checkbox that keeps its own state, starting off.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// Whether the checkbox stands for a set of which only some are on, as a "select all" over a partial selection does: filled as when on, and announced as mixed. A press while it is true turns `selected` on, whatever it held, and fires `on_toggle` with `true`; it is the caller's to set this back to false once the set is all on or all off.
    #[props(into, default)]
    pub indeterminate: Reactive<bool>,
    /// What the checked box's color says: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which its fill and the ink of its mark are worked out.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the checkbox is drawn: its box, mark and label, and the control height its row stands at, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the checkbox is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no pointer, key or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the new state on every toggle.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// Amends the paint of the box — the checkbox's **principal surface** — checked and unchecked. See [`telar::amend_surface`] for when a theme token or [`CheckboxTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let selected: Binding<bool> = props
    .selected
    .clone()
    .unwrap_or_else(|| signal(false).into());
let lit = {
    let (selected, indeterminate) = (selected.clone(), props.indeterminate.clone());
    move || indeterminate.get() || selected.get()
};
let state = {
    let (selected, indeterminate) = (selected.clone(), props.indeterminate.clone());
    move || match indeterminate.get() {
        true => Toggled::Mixed,
        false => Toggled::from(selected.get()),
    }
};
let part = PartMember::find();
let press = {
    let (part, selected, indeterminate, on_toggle) = (
        part.clone(),
        selected.clone(),
        props.indeterminate.clone(),
        props.on_toggle.clone(),
    );
    move || {
        part.pressed();
        let next = indeterminate.get() || !selected.get();
        selected.set(next);
        if let Some(on_toggle) = &on_toggle {
            on_toggle.run(next);
        }
    }
};
let member = FieldMember::find();
let has_caption = !props.label_hidden && props.label_placement.is_some();
let placement = props.label_placement.unwrap_or_default();
let label_follows = !props.label_hidden && !has_caption;
let caption_mark = member.caption_mark();
{
    let (held, selected) = (selected.clone(), selected.clone());
    member.holds(move || held.get());
    member.missing_when(MissingValue::Check, move || !selected.get());
}
let disabled = member.disabled(props.disabled.clone());
let invalid = member.invalid();
let card = use_membership::<ControlCardContext>();
let described = {
    let (own, field, card) = (
        props.description.clone(),
        member.description(),
        card.clone(),
    );
    move || {
        said_together([
            own.get(),
            card.as_ref().and_then(ControlCardContext::description),
            field(),
        ])
    }
};
let required = member.required();
let tokens = memo(CheckboxTokens::current);
let framed = use_membership::<FramedContext>();
if let Some(frame) = &framed {
    frame.stands(move || tokens.get().size(size));
}
if label_follows {
    member.label_starts_at(move || tokens.get().size(size) + shared::gap_md(size));
}
if let Some(card) = &card {
    let (lit, disabled) = (lit.clone(), disabled.clone());
    card.holds(lit, disabled, props.tone.clone());
    if label_follows {
        card.label_starts_at(move || tokens.get().size(size) + shared::gap_md(size));
    }
}
let held = card
    .as_ref()
    .map_or_else(|| signal(None), ControlCardContext::focus);
let carded = card.is_some();
let reach = part.reached_by(held, {
    let disabled = disabled.clone();
    move || !disabled()
});

[view]
if has_caption
    captioned size:size label:props.label placement:placement required:caption_mark focus:held activates
        row
            view control
else
    view control

[view "control"]
// Named by the label itself rather than by the text it draws, so a hidden label still names it.
col font_size:(size.text_scale())em color:(if disabled() { shared::muted() } else { $text.ink })
        role:checkbox toggled:(state()) disabled:(disabled()) a11y_label:$props.label on_press:(move |_| press())
        described:(described()) invalid:(invalid()) required:(required()) ringed_by_frame:(carded) track_focus_id:held reached_by:reach
    control_label label:props.label label_hidden:props.label_hidden captioned:has_caption required:(required())
            description:props.description size:size
        checkbox_box state:(state()) tone:props.tone size:size disabled:(disabled()) invalid:(invalid()) style:props.style
