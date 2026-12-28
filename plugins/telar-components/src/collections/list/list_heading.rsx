[logic]
use crate::collections::list::list::ListTokens;
use crate::shared;
use telar::ControlSize;

/// A heading's text as a share of the labels it stands over.
const HEADING_RATIO: f32 = 0.85;

/// A heading over the rows of a group, quiet, its start lined up with the rows' labels. A reader hears it as the name of the group around the rows instead.
pub(crate) struct Props {
    /// What the group is called.
    pub label: Reactive<String>,
    /// How large the heading is drawn.
    pub size: ControlSize,
    /// How far past the start of a row's own padding the rows' labels start, where the columns the rows keep for a tick and for what sits before them end.
    pub lead: Reactive<f32>,
    /// Whether the heading is drawn now: a search leaves out that of a group it finds nothing in.
    pub drawn: Reactive<bool>,
}

let size = props.size;
let tokens = memo(ListTokens::current);

[view]
row align:center shown:$props.drawn a11y:hidden
        pad_y:(shared::gap_xs(size)) pad_start:($tokens.pad_x(size) + $props.lead) pad_end:($tokens.pad_x(size))
        color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    text "{$props.label}" text_wrap:nowrap font_size:(size.text_scale() * HEADING_RATIO)em
