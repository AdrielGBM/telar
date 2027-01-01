[logic]
use crate::collections::list::item::ListTokens;
use crate::shared;
use crate::shared::declared_rows::ShownRow;
use crate::shared::rows::RowKey;
use telar::{ControlSize, ReadSignal};

/// A heading's text as a share of the labels it stands over.
const HEADING_RATIO: f32 = 0.85;

/// A heading over the rows of a group, quiet, its start lined up with the rows' labels. A reader hears it as the name of the group around the rows instead, and a search leaves out that of a group it finds nothing in.
pub(crate) struct Props<K: RowKey> {
    /// The heading.
    pub row: ReadSignal<ShownRow<K>>,
    /// How large the heading is drawn.
    pub size: ControlSize,
    /// How far past the start of a row's own padding the rows' labels start, where the columns the rows keep for a tick and for what sits before them end.
    pub lead: Reactive<f32>,
}

let (size, shown) = (props.size, props.row);
let tokens = memo(ListTokens::current);

[view]
row align:center shown:(shown.with(|row| row.drawn)) a11y:hidden
        pad_y:(shared::gap_xs(size)) pad_start:($tokens.pad_x(size) + $props.lead) pad_end:($tokens.pad_x(size))
        color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    text "{shown.with(|shown| shown.row.text.clone())}" shrink:1 min_width:0 text_wrap:nowrap max_lines:1 ellipsis font_size:(size.text_scale() * HEADING_RATIO)em
