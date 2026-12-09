[logic]
use crate::shared;
use telar::ControlSize;

/// What a [`popover`](crate::popover)'s panel holds, beside its trigger or on a sheet: its description, then what the popover holds, scrolling together where the panel is too short for them.
pub(crate) struct Props {
    /// What the panel is called, which its scroll is named by too.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn quiet over what the panel holds. `None` (the default) draws nothing.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// How large the space between what it holds is.
    #[props(default)]
    pub size: ControlSize,
    /// What the panel holds, in a column.
    #[props(default)]
    pub children: Children,
}

let size = props.size;

[view]
scroll shrink:1 min_height:0 a11y_label:$props.label
    col gap:(shared::gap_md(size))
        if let Some(description) = props.description.clone()
            text "{$description}" color:(shared::muted()) a11y:hidden
        children props.children
