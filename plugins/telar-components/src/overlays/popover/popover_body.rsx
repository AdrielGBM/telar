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
    /// Space between the panel's sides and what it holds, where the bar of its scroll stands. The panel keeps [`panel_pad_y`] of it above and below.
    #[props(into, default)]
    pub pad: Reactive<f32>,
    /// How large the space between what it holds is.
    #[props(default)]
    pub size: ControlSize,
    /// What the panel holds, in a column.
    #[props(default)]
    pub children: Children,
}

/// Space the scroll itself keeps above and below what it holds: the underline of a last line may be drawn past the line's box, where the scroll would cut it.
const LINE_ROOM: f32 = 2.0;

/// What a panel padded by `pad` keeps of it above and below its body, the rest being the body's own.
pub(crate) fn panel_pad_y(pad: f32) -> f32 {
    (pad - LINE_ROOM).max(0.0)
}

let size = props.size;

[view]
scroll shrink:1 min_height:0 pad_x:$props.pad pad_y:(LINE_ROOM.min($props.pad)) a11y_label:$props.label
    col gap:(shared::gap_md(size))
        if let Some(description) = $props.description
            text "{$description}" color:(shared::muted()) a11y:hidden
        children props.children
