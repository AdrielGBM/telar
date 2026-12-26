[logic]
use crate::shared;
use telar::ControlSize;

/// What the panel of a [`popover`](crate::popover) or a [`hover_card`](crate::hover_card) holds, beside its trigger or on a sheet: its description, then what the caller put in it, scrolling together where the panel is too short for them.
pub(crate) struct Props {
    /// What the panel is called, which its scroll is named by too.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn quiet over what the panel holds. `None` (the default) draws nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Space between the panel's sides and what it holds, where the bar of its scroll stands. The panel keeps the same above and below.
    #[props(into, default)]
    pub pad: Reactive<f32>,
    /// How large the space between what it holds is.
    #[props(default)]
    pub size: ControlSize,
    /// What the panel holds, in a column.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let room = {
    let pad = props.pad.clone();
    memo(move || shared::line_room(pad.get()))
};

[view]
scroll shrink:1 min_height:0 pad_x:$props.pad pad_y:$room margin_top:(-$room) margin_bottom:(-$room) a11y_label:$props.label
    col gap:(shared::gap_md(size))
        if let Some(description) = $props.description
            text "{$description}" color:(shared::muted()) a11y:hidden
        children props.children
