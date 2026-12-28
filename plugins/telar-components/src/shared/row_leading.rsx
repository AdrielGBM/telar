[logic]
use crate::shared;
use telar::ControlSize;

/// The column before a row's label, at least an icon wide and centered on what it holds.
pub(crate) struct Props {
    /// Whether the column stands, holding what sits before the label or kept empty so the label lines up with the labels of rows that have something there.
    #[props(into)]
    pub kept: Reactive<bool>,
    /// The size of the row: the column is at least an icon of it wide.
    #[props(default)]
    pub size: ControlSize,
    /// What sits before the label: an icon, a spinner.
    #[props(default)]
    pub children: Children,
}

let size = props.size;

[view]
row align:center justify:center shrink:0 shown:$props.kept min_width:(shared::icon_size(size))
    children props.children
