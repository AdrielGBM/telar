[logic]
use crate::forms::field::context::said_together;
use crate::forms::field_group::context::FieldGroupContext;
use crate::forms::field_group::label_column::LabelColumn;
use crate::forms::form::context::ErrorsShown;
use crate::shared;
use crate::strings;
use telar::{Axis, ControlSize, HeadingLevel, NodeId, use_membership};

/// A set of controls under one name: a legend over them that names the group to a reader, what describes the group, and the errors saying why the choice made in it is wrong.
///
/// A reader entering the group hears its name, then that a choice in it is required while it is, its description and each error it shows, and is told it is invalid while it shows any; the members are read inside it. Required is said in the description rather than as a state, since a group is not filled in itself: its members are, and no one of them is required on its own. The errors stand under the members, a line each in the danger tone, and are announced as they appear, without taking focus.
///
/// The legend of a group inside no other is a title over what it holds: the outline's third step (`1.25` of the text), in the theme's strong weight, as a `heading` of that level is drawn. A group inside another group's members draws its legend at the size of its members' labels, in the same strong weight, so a nested group reads as a part of the one around it rather than a title of its own; it knows it is nested from the [`FieldGroupContext`] around it, with no prop to say so.
///
/// Inside a [`form`](crate::form), its errors show once the person has left the group or tried to submit the form, so a group nobody has reached yet is not drawn wrong, and as they arrive once what its members hold was sent; outside one, they show at once.
///
/// Its members find it through a [`FieldMember`](crate::FieldMember) as they build, and are disabled while it is, in addition to while they are themselves. A member inside a [`field`](crate::field) of its own is described by that field, and the group by its own description and errors.
pub struct Props {
    /// What the group is called: the legend drawn over its members, and its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the legend undrawn while it stays the name a reader hears, for a group whose meaning the place around it already shows. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// The controls the group holds, which find it as they build.
    #[props(default)]
    pub children: Children,
    /// Help drawn under the legend in the quieter ink of a caption, and said to a reader after the group's name. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Each thing wrong with the choice made in the group now, one message to each, as "Choose at least one": drawn under the members, a line each in the danger tone, and announced as it appears; said to a reader after the description, in order; and making the group invalid while it shows any. One message is written as it is, and an `Option` of one is that message or none. Empty (the default) is a group with nothing wrong.
    #[props(into, default)]
    pub error: Reactive<Vec<String>>,
    /// Whether a choice must be made in the group before what it belongs to is submitted: a mark after the legend shows it, and a reader hears that it is, first in what describes the group.
    #[props(into, default)]
    pub required: Reactive<bool>,
    /// Whether every member is unavailable, whatever its own `disabled` says: none takes a press, Tab skips them, a reader hears each disabled, and each draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// The way the members run: one under the other (`vertical`, the default), or side by side from the inline start, wrapping onto a further line where the width runs out (`horizontal`).
    #[props(default = Axis::Vertical)]
    pub orientation: Axis,
    /// The column the labels beside its members' controls stand in (`label_placement:(LabelPlacement::Beside)`), each as wide as the widest there: the groups of a page handed the same [`LabelColumn`] start their controls at one place. `None` (the default) is one of the group's own, for its members alone.
    #[props(some, default)]
    pub label_column: Option<LabelColumn>,
    /// How large the legend and the texts are drawn, and the space between the members: the size of the controls the group holds.
    #[props(default)]
    pub size: ControlSize,
}

/// How large a legend is drawn, as a share of the text of the group's size: a title over a group inside no other, and the size of the members' own labels for one nested in another, which reads as a part of it.
fn legend_scale(depth: usize) -> f32 {
    match depth {
        0 => shared::heading_scale(HeadingLevel::Three),
        _ => 1.0,
    }
}

let size = props.size;
let group = FieldGroupContext::new(
    props.disabled.clone(),
    use_membership::<FieldGroupContext>(),
);
let group = match props.label_column {
    Some(column) => group.with_label_column(column),
    None => group,
};
let node: RwSignal<Option<NodeId>> = signal(None);
let shown_errors = {
    let error = props.error.clone();
    let shown = ErrorsShown::follow(node, group.held().clone(), {
        let error = error.clone();
        move || !error.get().is_empty()
    });
    move || match shown.get() {
        true => error.get(),
        false => Vec::new(),
    }
};
let described = {
    let (required, description, shown_errors) = (
        props.required.clone(),
        props.description.clone(),
        shown_errors.clone(),
    );
    move || {
        said_together(
            [
                required.get().then(|| strings::text(strings::REQUIRED)),
                description.get(),
            ]
            .into_iter()
            .chain(shown_errors().into_iter().map(Some)),
        )
    }
};
let caption = size.text_scale() * shared::CAPTION_RATIO;
let legend = size.text_scale() * legend_scale(group.depth());

[view]
col track_node_id:node role:namedgroup a11y_label:$props.label described:(described())
        invalid:(!shown_errors().is_empty()) gap:(shared::gap_sm(size))
    // Hidden from a reader, whom the group's name already tells.
    if !props.label_hidden
        row gap:(shared::gap_xs(size)) font_size:(legend)em font_weight:$theme.font_weight_strong a11y:hidden
            text "{$props.label}"
            if $props.required
                text "{shared::REQUIRED_MARK}" color:(shared::error_ink())
    if let Some(description) = $props.description
        col font_size:(caption)em color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
            text "{$description}"
    col
        // Only a row wraps: a column that did would break into several where its height runs out, each as wide as its widest member rather than as the group.
        if props.orientation == Axis::Horizontal
            row gap:(shared::gap_md(size)) wrap
                children props.children member_of:group
        else
            col gap:(shared::gap_sm(size))
                children props.children member_of:group
        // Always present, so a reader already follows it when an error arrives in it.
        col role:status font_size:(caption)em
            for error in shown_errors()
                text "{error}" margin_top:(shared::gap_xs(size)) color:(shared::error_ink())
