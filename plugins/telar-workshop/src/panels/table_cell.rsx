[logic]
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

/// A cell of a table, ruled under like the rest of its row and spaced from its neighbors by its own padding, since a gap between the columns would break the rule.
pub(crate) struct Props {
    /// Starts its row, set in further from the edge of the table.
    #[props(default)]
    pub first: bool,
    /// Ends its row, set in further too.
    #[props(default)]
    pub last: bool,
    #[props(default)]
    pub children: Children,
}

let children = props.children;
let inset = |outer: bool| match outer {
    true => WORKBENCH_GRID * 1.5,
    false => WORKBENCH_GRID,
};
let (start, end) = (inset(props.first), inset(props.last));

[view]
row align:center pad_start:start pad_end:end pad_y:WORKBENCH_GRID stroke:(use_workbench_tokens().border_subtle) stroke_width_bottom:1
    children children
